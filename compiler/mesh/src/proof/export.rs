#[path = "glb.rs"]
mod glb;
#[path = "gltf.rs"]
mod gltf;
#[path = "json.rs"]
mod json;
#[path = "step.rs"]
mod step;

pub use glb::verify_glb_bytes;
#[cfg(test)]
pub(crate) use gltf::verify_gltf_bytes;
pub use step::verify_step_bytes;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExportFormat {
    Step,
    Glb,
    Gltf,
    StlBinary,
    StlAscii,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExportIssue {
    EmptyInput,
    InvalidUtf8,
    InvalidHeader,
    InvalidTrailer,
    MissingSection,
    UnbalancedSection,
    ZeroEntities,
    InvalidEntityId,
    DuplicateEntityId,
    DanglingEntityRef,
    NonFiniteNumber,
    InvalidLength,
    InvalidAlignment,
    InvalidChunk,
    MissingJsonChunk,
    InvalidJson,
    MissingGltfField,
    InvalidBinChunk,
    InvalidBase64,
    InvalidBufferView,
    InvalidAccessor,
    IndexOutOfRange,
    InvalidTriangleCount,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportProof {
    pub passed: bool,
    pub format: ExportFormat,
    pub byte_len: usize,
    pub element_count: usize,
    pub issues: Vec<ExportIssue>,
}

pub(super) fn push_unique(issues: &mut Vec<ExportIssue>, issue: ExportIssue) {
    if !issues.contains(&issue) {
        issues.push(issue);
    }
}

pub(super) fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    let raw: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_le_bytes(raw))
}

pub(super) fn read_f32_le(bytes: &[u8], offset: usize) -> Option<f32> {
    read_u32_le(bytes, offset).map(f32::from_bits)
}

const F32_EXP_MASK: u32 = 0x7f80_0000;
const F32_EXP_CARRY: u32 = 0x0080_0000;
const F32_SIGN_MASK: u32 = 0x8000_0000;

fn verify_stl_binary(bytes: &[u8], tri_count: u32) -> ExportProof {
    let mut issues = Vec::new();
    let count = usize::try_from(tri_count).unwrap_or(0);
    if count == 0 {
        push_unique(&mut issues, ExportIssue::InvalidTriangleCount);
    } else if let Some(body) = bytes.get(84..) {
        let (records, _) = body.as_chunks::<50>();
        if let Some(slice) = records.get(..count) {
            let mut bad = 0_u32;
            for tri in slice {
                let (words, _) = tri.as_chunks::<4>();
                for &w in words {
                    let bits = u32::from_le_bytes(w);
                    bad |= (bits & F32_EXP_MASK).wrapping_add(F32_EXP_CARRY) & F32_SIGN_MASK;
                }
                if bad != 0 {
                    push_unique(&mut issues, ExportIssue::NonFiniteNumber);
                    break;
                }
            }
        } else {
            push_unique(&mut issues, ExportIssue::NonFiniteNumber);
        }
    } else {
        push_unique(&mut issues, ExportIssue::NonFiniteNumber);
    }
    ExportProof {
        passed: issues.is_empty(),
        format: ExportFormat::StlBinary,
        byte_len: bytes.len(),
        element_count: count,
        issues,
    }
}

fn parse_three_finite(line: &str, prefix: &str) -> Option<bool> {
    let rest = line.strip_prefix(prefix)?;
    let mut it = rest.split_whitespace();
    let (a, b, c) = (it.next()?, it.next()?, it.next()?);
    if it.next().is_some() {
        return None;
    }
    Some(
        a.parse::<f64>().is_ok_and(f64::is_finite)
            && b.parse::<f64>().is_ok_and(f64::is_finite)
            && c.parse::<f64>().is_ok_and(f64::is_finite),
    )
}

fn parse_ascii_facet(lines: [&str; 7]) -> Result<bool, ExportIssue> {
    let [facet, outer, v0, v1, v2, end_loop, end_facet] = lines;
    let structure_ok = outer == "outer loop" && end_loop == "endloop" && end_facet == "endfacet";
    let (Some(n_ok), Some(a_ok), Some(b_ok), Some(c_ok)) = (
        parse_three_finite(facet, "facet normal "),
        parse_three_finite(v0, "vertex "),
        parse_three_finite(v1, "vertex "),
        parse_three_finite(v2, "vertex "),
    ) else {
        return Err(ExportIssue::InvalidTriangleCount);
    };
    if !structure_ok {
        return Err(ExportIssue::InvalidTriangleCount);
    }
    Ok(n_ok && a_ok && b_ok && c_ok)
}

fn verify_stl_ascii(bytes: &[u8]) -> ExportProof {
    let mut issues = Vec::new();
    let byte_len = bytes.len();
    let Ok(text) = std::str::from_utf8(bytes) else {
        let issue = if byte_len >= 84 {
            ExportIssue::InvalidLength
        } else {
            ExportIssue::InvalidUtf8
        };
        push_unique(&mut issues, issue);
        return ExportProof {
            passed: false,
            format: ExportFormat::StlAscii,
            byte_len,
            element_count: 0,
            issues,
        };
    };
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let Some(first) = lines.next() else {
        push_unique(&mut issues, ExportIssue::EmptyInput);
        return ExportProof {
            passed: false,
            format: ExportFormat::StlAscii,
            byte_len,
            element_count: 0,
            issues,
        };
    };
    let last = lines.next_back().unwrap_or(first);
    let starts_ok = first == "solid" || first.starts_with("solid ") || first.starts_with("solid\t");
    if !starts_ok {
        push_unique(
            &mut issues,
            if byte_len >= 84 {
                ExportIssue::InvalidLength
            } else {
                ExportIssue::InvalidHeader
            },
        );
    }
    let ends_ok =
        last == "endsolid" || last.starts_with("endsolid ") || last.starts_with("endsolid\t");
    if !ends_ok {
        push_unique(&mut issues, ExportIssue::InvalidTrailer);
    }

    let mut tri_count = 0_usize;
    while let Some(facet) = lines.next() {
        let (Some(outer), Some(v0), Some(v1), Some(v2), Some(end_loop), Some(end_facet)) = (
            lines.next(),
            lines.next(),
            lines.next(),
            lines.next(),
            lines.next(),
            lines.next(),
        ) else {
            push_unique(&mut issues, ExportIssue::InvalidTriangleCount);
            break;
        };
        match parse_ascii_facet([facet, outer, v0, v1, v2, end_loop, end_facet]) {
            Ok(all_finite) => {
                if !all_finite {
                    push_unique(&mut issues, ExportIssue::NonFiniteNumber);
                }
                tri_count = tri_count.saturating_add(1);
            }
            Err(issue) => {
                push_unique(&mut issues, issue);
                break;
            }
        }
    }
    if tri_count == 0 {
        push_unique(&mut issues, ExportIssue::InvalidTriangleCount);
    }

    ExportProof {
        passed: issues.is_empty(),
        format: ExportFormat::StlAscii,
        byte_len,
        element_count: tri_count,
        issues,
    }
}

#[must_use]
pub fn verify_stl_bytes(bytes: &[u8]) -> ExportProof {
    if bytes.is_empty() {
        return ExportProof {
            passed: false,
            format: ExportFormat::StlBinary,
            byte_len: 0,
            element_count: 0,
            issues: vec![ExportIssue::EmptyInput],
        };
    }
    if bytes.len() >= 84
        && let Some(tri_count) = read_u32_le(bytes, 80)
        && let Some(expected) = usize::try_from(tri_count)
            .ok()
            .and_then(|n| n.checked_mul(50))
            .and_then(|n| n.checked_add(84))
        && expected == bytes.len()
    {
        return verify_stl_binary(bytes, tri_count);
    }
    verify_stl_ascii(bytes)
}
