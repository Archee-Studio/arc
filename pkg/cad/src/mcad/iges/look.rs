use std::collections::BTreeMap;

use arc_kernel::geom::{Aabb3, Vec3};

use crate::mcad::error::StepError;
use crate::mcad::num::parse_finite_f64;

#[derive(Debug, Clone, PartialEq)]
pub struct IgesSummary {
    pub start_lines: usize,
    pub global_lines: usize,
    pub directory_entries: usize,
    pub parameter_lines: usize,
    pub entity_counts: BTreeMap<u32, usize>,
    pub point_count: usize,
    pub bounds: Option<Aabb3>,
}

fn section_rank(ch: u8) -> Option<u8> {
    match ch {
        b'S' => Some(0),
        b'G' => Some(1),
        b'D' => Some(2),
        b'P' => Some(3),
        b'T' => Some(4),
        _ => None,
    }
}

fn validate_type_128(fields: &[&str], points: &mut Vec<Vec3>) -> Result<(), StepError> {
    if fields.len() < 10 {
        return Err(StepError::MalformedIges {
            line: 0,
            reason: format!("type 128 header too short: {} fields", fields.len()),
        });
    }
    let parse_usize = |idx: usize, label: &str| -> Result<usize, StepError> {
        let raw = fields.get(idx).copied().unwrap_or("").trim();
        raw.parse::<usize>().map_err(|err| StepError::MalformedIges {
            line: 0,
            reason: format!("type 128 invalid {label} '{raw}': {err}"),
        })
    };
    let k1 = parse_usize(1, "K1")?;
    let k2 = parse_usize(2, "K2")?;
    let m1 = parse_usize(3, "M1")?;
    let m2 = parse_usize(4, "M2")?;
    if k1 < m1 || k2 < m2 {
        return Err(StepError::MalformedIges {
            line: 0,
            reason: format!("type 128 requires K>=M, got K1={k1},M1={m1},K2={k2},M2={m2}"),
        });
    }
    for (idx, flag) in [(5, "PROP1"), (6, "PROP2"), (7, "PROP3"), (8, "PROP4"), (9, "PROP5")] {
        let v = parse_usize(idx, flag)?;
        if v > 1 {
            return Err(StepError::MalformedIges {
                line: 0,
                reason: format!("type 128 {flag} must be 0 or 1, got {v}"),
            });
        }
    }
    let knots_u = k1.checked_add(m1).and_then(|v| v.checked_add(2)).ok_or(StepError::IntegerOverflow { context: "iges.128.ku" })?;
    let knots_v = k2.checked_add(m2).and_then(|v| v.checked_add(2)).ok_or(StepError::IntegerOverflow { context: "iges.128.kv" })?;
    let nu = k1.checked_add(1).ok_or(StepError::IntegerOverflow { context: "iges.128.nu" })?;
    let nv = k2.checked_add(1).ok_or(StepError::IntegerOverflow { context: "iges.128.nv" })?;
    let n_cp = nu.checked_mul(nv).ok_or(StepError::IntegerOverflow { context: "iges.128.ncp" })?;
    let expected = 10_usize
        .saturating_add(knots_u)
        .saturating_add(knots_v)
        .saturating_add(n_cp)
        .saturating_add(n_cp.saturating_mul(3))
        .saturating_add(4);
    if fields.len() < expected {
        return Err(StepError::MalformedIges {
            line: 0,
            reason: format!("type 128 expected {expected} fields, got {}", fields.len()),
        });
    }
    let check_knots = |start: usize, count: usize, ctx: &'static str| -> Result<(), StepError> {
        let mut prev = f64::NEG_INFINITY;
        for i in 0..count {
            let val = parse_finite_f64(fields.get(start + i).copied().unwrap_or(""), ctx)?;
            if val + 1e-12 < prev {
                return Err(StepError::MalformedIges {
                    line: 0,
                    reason: format!("{ctx} knots must be non-decreasing"),
                });
            }
            prev = val;
        }
        Ok(())
    };
    let ku_start = 10_usize;
    let kv_start = ku_start + knots_u;
    let w_start = kv_start + knots_v;
    let cp_start = w_start + n_cp;
    let b_start = cp_start + n_cp * 3;
    check_knots(ku_start, knots_u, "iges.128.ku")?;
    check_knots(kv_start, knots_v, "iges.128.kv")?;
    for i in 0..n_cp {
        let w = parse_finite_f64(fields.get(w_start + i).copied().unwrap_or(""), "iges.128.w")?;
        if w <= 0.0 {
            return Err(StepError::MalformedIges {
                line: 0,
                reason: format!("type 128 weight must be positive, got {w}"),
            });
        }
    }
    for i in 0..n_cp {
        let base = cp_start + i * 3;
        let x = parse_finite_f64(fields.get(base).copied().unwrap_or(""), "iges.128.x")?;
        let y = parse_finite_f64(fields.get(base + 1).copied().unwrap_or(""), "iges.128.y")?;
        let z = parse_finite_f64(fields.get(base + 2).copied().unwrap_or(""), "iges.128.z")?;
        points.push(Vec3::new(x, y, z));
    }
    let u0 = parse_finite_f64(fields.get(b_start).copied().unwrap_or(""), "iges.128.u0")?;
    let u1 = parse_finite_f64(fields.get(b_start + 1).copied().unwrap_or(""), "iges.128.u1")?;
    let v0 = parse_finite_f64(fields.get(b_start + 2).copied().unwrap_or(""), "iges.128.v0")?;
    let v1 = parse_finite_f64(fields.get(b_start + 3).copied().unwrap_or(""), "iges.128.v1")?;
    if u1 < u0 || v1 < v0 {
        return Err(StepError::MalformedIges {
            line: 0,
            reason: format!("type 128 invalid parameter domain [{u0},{u1}]x[{v0},{v1}]"),
        });
    }
    Ok(())
}

fn parse_seq_7(slice: &str, line_no: usize) -> Result<usize, StepError> {
    let t = slice.trim();
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
        return Err(StepError::MalformedIges {
            line: line_no,
            reason: format!("invalid sequence '{t}'"),
        });
    }
    let seq = t
        .parse::<usize>()
        .map_err(|err| StepError::MalformedIges { line: line_no, reason: err.to_string() })?;
    if seq == 0 || seq > 9_999_999 {
        return Err(StepError::MalformedIges {
            line: line_no,
            reason: format!("sequence {seq} out of range 1..=9999999"),
        });
    }
    Ok(seq)
}

pub fn look_iges(input: &str) -> Result<IgesSummary, StepError> {
    let mut counts = [0_usize; 5];
    let mut max_rank = 0_u8;
    let mut saw_any = false;
    let mut entity_counts: BTreeMap<u32, usize> = BTreeMap::new();
    let mut param_bufs: BTreeMap<usize, String> = BTreeMap::new();
    let mut term_counts: Option<[usize; 4]> = None;

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx.saturating_add(1);
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.len() != 80 || !line.is_ascii() {
            return Err(StepError::MalformedIges {
                line: line_no,
                reason: format!("expected 80 ASCII columns, got {}", line.len()),
            });
        }
        let sec = line.as_bytes().get(72).copied().ok_or(StepError::MalformedIges {
            line: line_no,
            reason: "missing section column".to_owned(),
        })?;
        let rank = section_rank(sec).ok_or_else(|| StepError::MalformedIges {
            line: line_no,
            reason: format!("invalid section code '{}'", char::from(sec)),
        })?;
        if saw_any && rank < max_rank {
            return Err(StepError::MalformedIges {
                line: line_no,
                reason: "section out of order".to_owned(),
            });
        }
        saw_any = true;
        max_rank = rank;

        let seq_str = line.get(73..80).ok_or(StepError::MalformedIges {
            line: line_no,
            reason: "missing sequence field".to_owned(),
        })?;
        let seq = parse_seq_7(seq_str, line_no)?;
        let slot = counts.get_mut(usize::from(rank)).ok_or(StepError::MalformedIges {
            line: line_no,
            reason: "invalid section rank".to_owned(),
        })?;
        let expected_seq = slot.saturating_add(1);
        if seq != expected_seq {
            return Err(StepError::MalformedIges {
                line: line_no,
                reason: format!("expected sequence {expected_seq}, got {seq}"),
            });
        }
        *slot = expected_seq;

        match sec {
            b'D' if seq % 2 == 1 => {
                let et_raw = line.get(0..8).unwrap_or("").trim();
                let et = et_raw.parse::<u32>().map_err(|err| StepError::MalformedIges {
                    line: line_no,
                    reason: format!("invalid entity type '{et_raw}': {err}"),
                })?;
                let c = entity_counts.entry(et).or_insert(0);
                *c = c.saturating_add(1);
            }
            b'P' => {
                let de_raw = line.get(64..72).unwrap_or("").trim();
                if let Ok(de_ptr) = de_raw.parse::<usize>() {
                    let chunk = line.get(0..64).unwrap_or("");
                    let entry = param_bufs.entry(de_ptr).or_default();
                    entry.push_str(chunk.trim_end());
                }
            }
            b'T' => {
                let s_t = parse_seq_7(line.get(1..8).unwrap_or(""), line_no)?;
                let g_t = parse_seq_7(line.get(9..16).unwrap_or(""), line_no)?;
                let d_t = parse_seq_7(line.get(17..24).unwrap_or(""), line_no)?;
                let p_t = parse_seq_7(line.get(25..32).unwrap_or(""), line_no)?;
                term_counts = Some([s_t, g_t, d_t, p_t]);
            }
            _ => {}
        }
    }

    if !saw_any {
        return Err(StepError::EmptyGeometry);
    }
    if counts[0] == 0 || counts[1] == 0 || counts[2] == 0 || counts[3] == 0 {
        return Err(StepError::MalformedIges {
            line: 0,
            reason: "IGES requires non-empty S, G, D, and P sections".to_owned(),
        });
    }
    if counts[2] % 2 != 0 {
        return Err(StepError::MalformedIges {
            line: counts[2],
            reason: "directory section must have even line count".to_owned(),
        });
    }
    let Some(declared) = term_counts else {
        return Err(StepError::MalformedIges {
            line: 0,
            reason: "missing terminate (T) section".to_owned(),
        });
    };
    if declared != [counts[0], counts[1], counts[2], counts[3]] {
        return Err(StepError::MalformedIges {
            line: 0,
            reason: format!(
                "terminate counts {declared:?} do not match actual {:?}",
                [counts[0], counts[1], counts[2], counts[3]]
            ),
        });
    }

    let mut points = Vec::new();
    let mut point_count = 0_usize;
    for raw in param_bufs.values() {
        let trimmed = raw.trim().trim_end_matches(';');
        let fields: Vec<&str> = trimmed.split(',').collect();
        match fields.first().copied() {
            Some("116") if fields.len() >= 4 => {
                let x = parse_finite_f64(fields.get(1).copied().unwrap_or(""), "iges.116.x")?;
                let y = parse_finite_f64(fields.get(2).copied().unwrap_or(""), "iges.116.y")?;
                let z = parse_finite_f64(fields.get(3).copied().unwrap_or(""), "iges.116.z")?;
                points.push(Vec3::new(x, y, z));
                point_count = point_count.saturating_add(1);
            }
            Some("110") if fields.len() >= 7 => {
                let x1 = parse_finite_f64(fields.get(1).copied().unwrap_or(""), "iges.110.x1")?;
                let y1 = parse_finite_f64(fields.get(2).copied().unwrap_or(""), "iges.110.y1")?;
                let z1 = parse_finite_f64(fields.get(3).copied().unwrap_or(""), "iges.110.z1")?;
                let x2 = parse_finite_f64(fields.get(4).copied().unwrap_or(""), "iges.110.x2")?;
                let y2 = parse_finite_f64(fields.get(5).copied().unwrap_or(""), "iges.110.y2")?;
                let z2 = parse_finite_f64(fields.get(6).copied().unwrap_or(""), "iges.110.z2")?;
                points.push(Vec3::new(x1, y1, z1));
                points.push(Vec3::new(x2, y2, z2));
            }
            Some("128") => {
                validate_type_128(&fields, &mut points)?;
            }
            _ => {}
        }
    }
    let bounds = if points.is_empty() {
        None
    } else {
        Some(Aabb3::from_points(&points)?)
    };

    Ok(IgesSummary {
        start_lines: counts[0],
        global_lines: counts[1],
        directory_entries: counts[2] / 2,
        parameter_lines: counts[3],
        entity_counts,
        point_count,
        bounds,
    })
}
