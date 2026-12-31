use crate::error::SimError;

#[derive(Debug, Clone, PartialEq)]
pub struct ReactionForceTotal {
    pub set_name: String,
    pub time: Option<f64>,
    pub total_n: [f64; 3],
    pub nodal_rf: Vec<(usize, [f64; 3])>,
}

fn dat_err(detail: String) -> SimError {
    SimError::InvalidOutput { backend: "calculix", detail }
}

fn parse_finite_f64(raw: &str) -> Result<f64, SimError> {
    let trimmed = raw.trim();
    let val = if trimmed.contains(['D', 'd']) {
        trimmed.replace(['D', 'd'], "E").parse::<f64>()
    } else {
        trimmed.parse::<f64>()
    }
    .map_err(|e| dat_err(format!("invalid float '{raw}' in dat output: {e}")))?;
    if !val.is_finite() {
        return Err(dat_err(format!("non-finite float '{raw}' in dat output")));
    }
    Ok(val)
}

fn parse_set_and_time(header: &str, prefix: &str) -> Option<(String, Option<f64>)> {
    let rest = header.strip_prefix(prefix)?.trim();
    if let Some((set_part, time_part)) = rest.split_once(" and time ") {
        let time = parse_finite_f64(time_part).ok()?;
        Some((set_part.trim().to_owned(), Some(time)))
    } else if !rest.is_empty() {
        Some((rest.to_owned(), None))
    } else {
        None
    }
}

fn parse_vec3_line(line: &str) -> Result<[f64; 3], SimError> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    if toks.len() != 3 {
        return Err(dat_err(format!("expected 3 RF components, got '{line}'")));
    }
    let [sx, sy, sz] = <[&str; 3]>::try_from(toks)
        .map_err(|_e| dat_err(format!("expected 3 RF components, got '{line}'")))?;
    Ok([
        parse_finite_f64(sx)?,
        parse_finite_f64(sy)?,
        parse_finite_f64(sz)?,
    ])
}

fn parse_nodal_rf_line(line: &str) -> Option<(usize, [f64; 3])> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    let [sid, sx, sy, sz] = <[&str; 4]>::try_from(toks).ok()?;
    let id = sid.parse::<usize>().ok()?;
    if id == 0 {
        return None;
    }
    let fx = parse_finite_f64(sx).ok()?;
    let fy = parse_finite_f64(sy).ok()?;
    let fz = parse_finite_f64(sz).ok()?;
    Some((id, [fx, fy, fz]))
}

struct NodalRfBlock {
    set_name: String,
    time: Option<f64>,
    rows: Vec<(usize, [f64; 3])>,
}

const TOTAL_PREFIX: &str = "total force (fx,fy,fz) for set ";
const FORCES_PREFIX: &str = "forces (fx,fy,fz) for set ";

pub fn parse_calculix_dat_rf_totals(
    dat_text: &str,
) -> Result<Vec<ReactionForceTotal>, SimError> {
    let mut totals = Vec::new();
    let mut awaiting_total: Option<(String, Option<f64>)> = None;
    let mut in_nodal: Option<NodalRfBlock> = None;
    let mut pending_nodal: Option<NodalRfBlock> = None;

    for raw_line in dat_text.lines() {
        let s = raw_line.trim();
        if let Some((set_name, time)) = awaiting_total.as_ref() {
            if s.is_empty() {
                continue;
            }
            let total_n = parse_vec3_line(s)?;
            let nodal_rf = match pending_nodal.take() {
                Some(prev) if &prev.set_name == set_name && prev.time == *time => prev.rows,
                _ => Vec::new(),
            };
            totals.push(ReactionForceTotal {
                set_name: set_name.clone(),
                time: *time,
                total_n,
                nodal_rf,
            });
            awaiting_total = None;
            continue;
        }
        if let Some((set_name, time)) = parse_set_and_time(s, TOTAL_PREFIX) {
            if let Some(prev) = in_nodal.take() {
                pending_nodal = Some(prev);
            }
            awaiting_total = Some((set_name, time));
            continue;
        }
        if let Some((set_name, time)) = parse_set_and_time(s, FORCES_PREFIX) {
            if let Some(prev) = in_nodal.take()
                && !prev.rows.is_empty()
            {
                let mut sum = [0.0_f64; 3];
                for &(_id, f) in &prev.rows {
                    sum = [sum[0] + f[0], sum[1] + f[1], sum[2] + f[2]];
                }
                totals.push(ReactionForceTotal {
                    set_name: prev.set_name,
                    time: prev.time,
                    total_n: sum,
                    nodal_rf: prev.rows,
                });
            }
            in_nodal = Some(NodalRfBlock {
                set_name,
                time,
                rows: Vec::new(),
            });
            continue;
        }
        if let Some(block) = in_nodal.as_mut() {
            if s.is_empty() {
                continue;
            }
            if let Some(entry) = parse_nodal_rf_line(s) {
                block.rows.push(entry);
            } else if !block.rows.is_empty() {
                pending_nodal = in_nodal.take();
            }
        }
    }

    if let Some((set_name, _time)) = awaiting_total {
        return Err(dat_err(format!(
            "truncated total force block for set '{set_name}' in dat output"
        )));
    }
    if let Some(block) = in_nodal
        && !block.rows.is_empty()
    {
        let mut sum = [0.0_f64; 3];
        for &(_id, f) in &block.rows {
            sum = [sum[0] + f[0], sum[1] + f[1], sum[2] + f[2]];
        }
        totals.push(ReactionForceTotal {
            set_name: block.set_name,
            time: block.time,
            total_n: sum,
            nodal_rf: block.rows,
        });
    }
    if totals.is_empty() {
        return Err(dat_err(
            "missing reaction force total block in calculix dat output".to_owned(),
        ));
    }
    Ok(totals)
}

#[must_use]
pub fn find_rf_total<'a>(
    totals: &'a [ReactionForceTotal],
    set_name: &str,
) -> Option<&'a ReactionForceTotal> {
    totals.iter().rev().find(|entry| entry.set_name == set_name)
}

#[must_use]
pub fn sum_rf_totals(totals: &[ReactionForceTotal]) -> [f64; 3] {
    let mut sum = [0.0_f64; 3];
    for entry in totals {
        sum[0] += entry.total_n[0];
        sum[1] += entry.total_n[1];
        sum[2] += entry.total_n[2];
    }
    sum
}

pub fn compute_reaction_moment(
    entry: &ReactionForceTotal,
    nodes: &[[f64; 3]],
) -> Result<Option<[f64; 3]>, SimError> {
    if entry.nodal_rf.is_empty() {
        return Ok(None);
    }
    let mut m = [0.0_f64; 3];
    for &(id, f) in &entry.nodal_rf {
        let idx = id
            .checked_sub(1)
            .ok_or_else(|| dat_err("node id < 1 in dat RF block".to_owned()))?;
        let r = *nodes
            .get(idx)
            .ok_or_else(|| dat_err(format!("RF node index {idx} out of bounds")))?;
        m[0] += r[1] * f[2] - r[2] * f[1];
        m[1] += r[2] * f[0] - r[0] * f[2];
        m[2] += r[0] * f[1] - r[1] * f[0];
    }
    Ok(Some(m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_totals_only_multiple_sets_and_fortran_d() {
        let dat = concat!(
            "\n",
            " total force (fx,fy,fz) for set BRG_A and time  0.1000000E+01\n",
            "\n",
            "        0.000000D+00 -2.673140E+03  9.712900e+02\n",
            "\n",
            " total force (fx,fy,fz) for set BRG_B and time  0.1000000E+01\n",
            "\n",
            "       -0.000000E+00 -2.082860D+03  7.597500E+02\n",
            "\n",
            " total force (fx,fy,fz) for set SPIN_FIX and time  0.1000000E+01\n",
            "\n",
            "        0.000000E+00  0.000000E+00 -3.990000E-02\n",
        );
        let parsed = parse_calculix_dat_rf_totals(dat);
        assert!(parsed.is_ok());
        let Ok(totals) = parsed else { return };
        assert_eq!(totals.len(), 3);
        let rf_sum = sum_rf_totals(&totals);
        assert!((rf_sum[0] - 0.0).abs() < 1e-9);
        assert!((rf_sum[1] + 4756.0).abs() < 1e-4);
        assert!((rf_sum[2] - 1731.0001).abs() < 1e-4);
        let Some(brg_a) = find_rf_total(&totals, "BRG_A") else {
            assert!(find_rf_total(&totals, "BRG_A").is_some());
            return;
        };
        assert_eq!(brg_a.time, Some(1.0));
        assert!(brg_a.nodal_rf.is_empty());
    }

    #[test]
    fn parses_nodal_rf_with_total_and_computes_moment() {
        let dat = concat!(
            " forces (fx,fy,fz) for set ARC_BC and time  0.1000000E+01\n",
            "\n",
            "         1  0.000000E+00 -1.000000E+02  0.000000E+00\n",
            "         2  0.000000E+00 -2.000000E+02  0.000000E+00\n",
            "\n",
            " total force (fx,fy,fz) for set ARC_BC and time  0.1000000E+01\n",
            "\n",
            "        0.000000E+00 -3.000000E+02  0.000000E+00\n",
        );
        let parsed = parse_calculix_dat_rf_totals(dat);
        assert!(parsed.is_ok());
        let Ok(totals) = parsed else { return };
        assert_eq!(totals.len(), 1);
        let Some(entry) = find_rf_total(&totals, "ARC_BC") else {
            assert!(find_rf_total(&totals, "ARC_BC").is_some());
            return;
        };
        assert_eq!(entry.nodal_rf.len(), 2);
        let nodes = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        let mom = compute_reaction_moment(entry, &nodes);
        assert!(mom.is_ok());
        let Ok(Some(m)) = mom else { return };
        assert!((m[0]).abs() < 1e-12);
        assert!((m[1]).abs() < 1e-12);
        assert!((m[2] + 400.0).abs() < 1e-9);
    }

    #[test]
    fn rejects_missing_or_truncated_or_non_finite_dat() {
        assert!(matches!(
            parse_calculix_dat_rf_totals("no reaction forces here\n"),
            Err(SimError::InvalidOutput { backend: "calculix", .. })
        ));
        let truncated = " total force (fx,fy,fz) for set ARC_BC and time  0.1000000E+01\n\n";
        assert!(matches!(
            parse_calculix_dat_rf_totals(truncated),
            Err(SimError::InvalidOutput { backend: "calculix", .. })
        ));
        let bad_num = " total force (fx,fy,fz) for set ARC_BC and time  0.1000000E+01\n\n 1.0 NaN 0.0\n";
        assert!(matches!(
            parse_calculix_dat_rf_totals(bad_num),
            Err(SimError::InvalidOutput { backend: "calculix", .. })
        ));
    }
}
