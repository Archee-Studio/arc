use std::fmt::Write;

use arc_geom::Vec3;

use super::error::CaeError;
use super::model::{
    BcEntry, BcKind, CaeElement, CaeMesh, CaeNode, ElementKind, LiftReport, MaterialSpec,
    normalize_zero,
};

const MAX_EXP_ABS: u64 = 308;
const MAX_MANTISSA_DIGITS: u64 = 18;

fn pow10_pos(mut exp: u64) -> f64 {
    let mut acc = 1.0_f64;
    let mut base = 10.0_f64;
    while exp > 0 {
        if (exp & 1) == 1 {
            acc *= base;
        }
        exp >>= 1;
        if exp > 0 {
            base *= base;
        }
    }
    acc
}

pub fn parse_nastran_float(text: &str) -> Result<f64, CaeError> {
    let s = text.trim();
    if s.is_empty() {
        return Err(CaeError::EmptyInput);
    }
    let bytes = s.as_bytes();
    let mut i = 0_usize;
    let mut neg = false;
    if let Some(&b) = bytes.get(i) {
        if b == b'-' {
            neg = true;
            i += 1;
        } else if b == b'+' {
            i += 1;
        }
    }

    let mut mant = 0.0_f64;
    let mut sig_digits = 0_u64;
    let mut frac_digits = 0_u64;
    let mut extra_int_digits = 0_u64;
    let mut seen_dot = false;
    let mut seen_digit = false;

    while let Some(&b) = bytes.get(i) {
        if b.is_ascii_digit() {
            seen_digit = true;
            let d = f64::from(b - b'0');
            if sig_digits < MAX_MANTISSA_DIGITS {
                mant = mant * 10.0 + d;
                if sig_digits > 0 || b != b'0' {
                    sig_digits += 1;
                }
                if seen_dot {
                    frac_digits += 1;
                }
            } else if !seen_dot {
                extra_int_digits += 1;
            }
            i += 1;
        } else if b == b'.' {
            if seen_dot {
                return Err(CaeError::InvalidNumber { value: s.to_owned() });
            }
            seen_dot = true;
            i += 1;
        } else {
            break;
        }
    }

    if !seen_digit {
        return Err(CaeError::InvalidNumber { value: s.to_owned() });
    }

    let mut exp_neg = false;
    let mut exp_mag = 0_u64;
    if let Some(&b) = bytes.get(i) {
        if matches!(b, b'e' | b'E' | b'd' | b'D') {
            i += 1;
            let &sb = bytes
                .get(i)
                .ok_or_else(|| CaeError::InvalidNumber { value: s.to_owned() })?;
            if sb == b'-' {
                exp_neg = true;
                i += 1;
            } else if sb == b'+' {
                i += 1;
            }
        } else if b == b'-' {
            exp_neg = true;
            i += 1;
        } else if b == b'+' {
            i += 1;
        } else {
            return Err(CaeError::InvalidNumber { value: s.to_owned() });
        }

        let mut exp_digits = 0_u64;
        while let Some(&eb) = bytes.get(i) {
            if !eb.is_ascii_digit() {
                return Err(CaeError::InvalidNumber { value: s.to_owned() });
            }
            if exp_mag > 100_000 {
                return Err(CaeError::ExponentOutOfRange { value: s.to_owned() });
            }
            exp_mag = exp_mag * 10 + u64::from(eb - b'0');
            exp_digits += 1;
            i += 1;
        }
        if exp_digits == 0 {
            return Err(CaeError::InvalidNumber { value: s.to_owned() });
        }
    }

    let mut adj_pos = extra_int_digits;
    let mut adj_neg = frac_digits;
    if exp_neg {
        if exp_mag > MAX_EXP_ABS + adj_pos {
            return Err(CaeError::ExponentOutOfRange { value: s.to_owned() });
        }
        adj_neg += exp_mag;
    } else {
        if exp_mag > MAX_EXP_ABS + adj_neg {
            return Err(CaeError::ExponentOutOfRange { value: s.to_owned() });
        }
        adj_pos += exp_mag;
    }

    let mut val = mant;
    if val != 0.0 {
        if adj_pos >= adj_neg {
            let net = adj_pos - adj_neg;
            if net > MAX_EXP_ABS {
                return Err(CaeError::ExponentOutOfRange { value: s.to_owned() });
            }
            val *= pow10_pos(net);
        } else {
            let net = adj_neg - adj_pos;
            if net > MAX_EXP_ABS {
                val = 0.0;
            } else {
                val /= pow10_pos(net);
            }
        }
    }

    if !val.is_finite() {
        return Err(CaeError::Overflow { field: "nastran float" });
    }
    Ok(if neg { -val } else { val })
}

pub fn format_nastran_float_8(v: f64) -> Result<String, CaeError> {
    if !v.is_finite() {
        return Err(CaeError::NonFiniteValue { field: "nastran float output", value: v });
    }
    let clean = normalize_zero(v);
    if clean == 0.0 {
        return Ok("     0.0".to_owned());
    }
    let raw = format!("{clean:.1e}");
    let compact = raw.replace("e-", "-").replace("e+", "+").replace('e', "+");
    if compact.len() <= 8 {
        return Ok(format!("{compact:>8}"));
    }
    Err(CaeError::Format {
        detail: format!("value {clean} does not fit in 8-column field"),
    })
}

fn fmt_write_err(err: std::fmt::Error) -> CaeError {
    CaeError::Format { detail: err.to_string() }
}

fn fmt_field_wide(v: f64) -> Result<String, CaeError> {
    if !v.is_finite() {
        return Err(CaeError::NonFiniteValue { field: "nastran float output", value: v });
    }
    let clean = normalize_zero(v);
    Ok(format!("{clean:.12e}"))
}

pub fn emit_nastran_bdf(mesh: &CaeMesh) -> Result<String, CaeError> {
    if mesh.nodes.is_empty() || mesh.elements.is_empty() {
        return Err(CaeError::EmptyMesh);
    }
    let _node_map = mesh.node_index_map()?;
    let nodes = mesh.canonical_nodes();
    let elems = mesh.canonical_elements();

    let mut out = String::new();
    writeln!(&mut out, "BEGIN BULK").map_err(fmt_write_err)?;

    for node in &nodes {
        let sx = fmt_field_wide(node.pos.x)?;
        let sy = fmt_field_wide(node.pos.y)?;
        let sz = fmt_field_wide(node.pos.z)?;
        writeln!(&mut out, "GRID,{},0,{sx},{sy},{sz}", node.id).map_err(fmt_write_err)?;
    }

    for elem in &elems {
        if elem.nodes.len() != elem.kind.node_count() {
            return Err(CaeError::ArityMismatch {
                element_id: elem.id,
                expected: elem.kind.node_count(),
                actual: elem.nodes.len(),
            });
        }
        write!(&mut out, "{},{},{}", elem.kind.nastran_card(), elem.id, elem.material_id)
            .map_err(fmt_write_err)?;
        for nid in &elem.nodes {
            write!(&mut out, ",{nid}").map_err(fmt_write_err)?;
        }
        writeln!(&mut out).map_err(fmt_write_err)?;
    }

    for mat in mesh.material_groups.values() {
        let se = fmt_field_wide(mat.youngs_modulus)?;
        let snu = fmt_field_wide(mat.poissons_ratio)?;
        let srho = fmt_field_wide(mat.density)?;
        writeln!(&mut out, "MAT1,{},{se},,{snu},{srho}", mat.id).map_err(fmt_write_err)?;
    }

    for entries in mesh.bc_sets.values() {
        for bc in entries {
            match bc.kind {
                BcKind::Spc1 => {
                    write!(&mut out, "SPC1,{},{}", bc.set_id, bc.components)
                        .map_err(fmt_write_err)?;
                    for nid in &bc.node_ids {
                        write!(&mut out, ",{nid}").map_err(fmt_write_err)?;
                    }
                    writeln!(&mut out).map_err(fmt_write_err)?;
                }
                BcKind::Force => {
                    let nid = bc.node_ids.first().copied().unwrap_or(0);
                    let sf = fmt_field_wide(bc.magnitude)?;
                    let dx = fmt_field_wide(bc.direction.x)?;
                    let dy = fmt_field_wide(bc.direction.y)?;
                    let dz = fmt_field_wide(bc.direction.z)?;
                    writeln!(&mut out, "FORCE,{},{nid},0,{sf},{dx},{dy},{dz}", bc.set_id)
                        .map_err(fmt_write_err)?;
                }
            }
        }
    }

    writeln!(&mut out, "ENDDATA").map_err(fmt_write_err)?;
    Ok(out)
}

fn split_nastran_fields(line: &str) -> Vec<&str> {
    if line.contains(',') {
        line.split(',').map(str::trim).collect()
    } else {
        let bytes = line.as_bytes();
        let mut fields = Vec::new();
        let mut idx = 0_usize;
        while idx < bytes.len() && fields.len() < 10 {
            let end = (idx + 8).min(bytes.len());
            if let Some(slice) = line.get(idx..end) {
                fields.push(slice.trim());
            }
            idx = end;
        }
        fields
    }
}

fn field_str<'a>(fields: &'a [&'a str], idx: usize, line_no: usize) -> Result<&'a str, CaeError> {
    fields.get(idx).copied().ok_or_else(|| CaeError::InvalidFormat {
        line: line_no,
        detail: format!("missing field index {idx}"),
    })
}

fn field_u64(fields: &[&str], idx: usize, line_no: usize) -> Result<u64, CaeError> {
    let raw = field_str(fields, idx, line_no)?;
    raw.parse::<u64>().map_err(|err| CaeError::InvalidFormat {
        line: line_no,
        detail: format!("invalid uint '{raw}': {err}"),
    })
}

fn field_f64(fields: &[&str], idx: usize, line_no: usize) -> Result<f64, CaeError> {
    let raw = field_str(fields, idx, line_no)?;
    if raw.is_empty() {
        return Ok(0.0);
    }
    parse_nastran_float(raw)
}

fn parse_element_card(
    kind: ElementKind,
    fields: &[&str],
    line_no: usize,
) -> Result<CaeElement, CaeError> {
    let eid = field_u64(fields, 1, line_no)?;
    let pid = field_u64(fields, 2, line_no)?;
    let need = kind.node_count();
    let mut nodes = Vec::with_capacity(need);
    for k in 0..need {
        nodes.push(field_u64(fields, 3 + k, line_no)?);
    }
    Ok(CaeElement { id: eid, kind, material_id: pid, nodes })
}

pub fn lift_nastran_bdf(text: &str) -> Result<(CaeMesh, LiftReport), CaeError> {
    if text.trim().is_empty() {
        return Err(CaeError::EmptyInput);
    }
    let mut mesh = CaeMesh::new();
    let mut seen_begin = false;
    let mut seen_end = false;
    let mut skipped_sections = Vec::new();

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('$') {
            continue;
        }
        let upper = line.to_ascii_uppercase();
        if upper == "BEGIN BULK" {
            seen_begin = true;
            continue;
        }
        if upper == "ENDDATA" {
            seen_end = true;
            break;
        }
        if !seen_begin {
            skipped_sections.push(line.to_owned());
            continue;
        }

        let fields = split_nastran_fields(line);
        let card = field_str(&fields, 0, line_no)?.to_ascii_uppercase();
        match card.as_str() {
            "GRID" => {
                let id = field_u64(&fields, 1, line_no)?;
                let x = field_f64(&fields, 3, line_no)?;
                let y = field_f64(&fields, 4, line_no)?;
                let z = field_f64(&fields, 5, line_no)?;
                mesh.nodes.push(CaeNode { id, pos: Vec3::new(x, y, z) });
            }
            "CBAR" => mesh.elements.push(parse_element_card(ElementKind::Bar2, &fields, line_no)?),
            "CTRIA3" => mesh.elements.push(parse_element_card(ElementKind::Tri3, &fields, line_no)?),
            "CQUAD4" => mesh.elements.push(parse_element_card(ElementKind::Quad4, &fields, line_no)?),
            "CTETRA" => mesh.elements.push(parse_element_card(ElementKind::Tet4, &fields, line_no)?),
            "CHEXA" => mesh.elements.push(parse_element_card(ElementKind::Hex8, &fields, line_no)?),
            "MAT1" => {
                let id = field_u64(&fields, 1, line_no)?;
                let youngs_modulus = field_f64(&fields, 2, line_no)?;
                let poissons_ratio = field_f64(&fields, 4, line_no)?;
                let density = if fields.len() > 5 {
                    field_f64(&fields, 5, line_no)?
                } else {
                    0.0
                };
                let _prev = mesh.material_groups.insert(
                    id,
                    MaterialSpec { id, youngs_modulus, poissons_ratio, density },
                );
            }
            "SPC1" => {
                let set_id = field_u64(&fields, 1, line_no)?;
                let components = field_u64(&fields, 2, line_no)?;
                let mut node_ids = Vec::new();
                for fi in 3..fields.len() {
                    let s = field_str(&fields, fi, line_no)?;
                    if !s.is_empty() {
                        node_ids.push(field_u64(&fields, fi, line_no)?);
                    }
                }
                mesh.bc_sets.entry(set_id).or_default().push(BcEntry {
                    set_id,
                    kind: BcKind::Spc1,
                    components,
                    node_ids,
                    magnitude: 0.0,
                    direction: Vec3::ZERO,
                });
            }
            "FORCE" => {
                let set_id = field_u64(&fields, 1, line_no)?;
                let nid = field_u64(&fields, 2, line_no)?;
                let magnitude = field_f64(&fields, 4, line_no)?;
                let dx = field_f64(&fields, 5, line_no)?;
                let dy = field_f64(&fields, 6, line_no)?;
                let dz = field_f64(&fields, 7, line_no)?;
                mesh.bc_sets.entry(set_id).or_default().push(BcEntry {
                    set_id,
                    kind: BcKind::Force,
                    components: 0,
                    node_ids: vec![nid],
                    magnitude,
                    direction: Vec3::new(dx, dy, dz),
                });
            }
            other => {
                skipped_sections.push(other.to_owned());
            }
        }
    }

    if !seen_begin {
        return Err(CaeError::MissingSection { section: "BEGIN BULK" });
    }
    if !seen_end {
        return Err(CaeError::MissingSection { section: "ENDDATA" });
    }

    let report = LiftReport {
        lifted_nodes: mesh.nodes.len(),
        lifted_elements: mesh.elements.len(),
        skipped_sections,
    };
    Ok((mesh, report))
}
