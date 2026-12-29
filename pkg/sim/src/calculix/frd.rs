use std::collections::BTreeMap;

use crate::calculix::{StaticFeaCase, StaticFeaReport, finalize_report, von_mises_stress};
use crate::error::SimError;

fn frd_err(detail: String) -> SimError {
    SimError::InvalidOutput { backend: "calculix", detail }
}

fn parse_finite_f64(raw: &str) -> Result<f64, SimError> {
    let trimmed = raw.trim();
    let v = if trimmed.contains(['D', 'd']) {
        trimmed.replace(['D', 'd'], "E").parse::<f64>()
    } else {
        trimmed.parse::<f64>()
    }
    .map_err(|e| frd_err(format!("invalid float '{raw}': {e}")))?;
    if !v.is_finite() {
        return Err(frd_err(format!("non-finite float '{raw}'")));
    }
    Ok(v)
}

fn parse_frd_line<const N: usize>(line: &str) -> Result<(usize, [f64; N]), SimError> {
    let rest = line
        .strip_prefix(" -1")
        .ok_or_else(|| frd_err(format!("bad row '{line}'")))?;
    let toks: Vec<&str> = rest.split_whitespace().collect();
    if toks.len() == N + 1 {
        let id = toks
            .first()
            .ok_or_else(|| frd_err("missing node id".to_owned()))?
            .parse::<usize>()
            .map_err(|e| frd_err(format!("invalid node id: {e}")))?;
        let mut vals = Vec::with_capacity(N);
        for tok in toks.iter().skip(1) {
            vals.push(parse_finite_f64(tok)?);
        }
        let arr: [f64; N] = vals
            .try_into()
            .map_err(|_e| frd_err("field count mismatch".to_owned()))?;
        return Ok((id, arr));
    }
    let id_s = rest
        .get(0..10)
        .ok_or_else(|| frd_err(format!("truncated node id in '{line}'")))?;
    let id = id_s
        .trim()
        .parse::<usize>()
        .map_err(|e| frd_err(format!("bad node id '{id_s}': {e}")))?;
    let mut vals = Vec::with_capacity(N);
    let mut off = 10_usize;
    for _ in 0..N {
        let end = off
            .checked_add(12)
            .ok_or_else(|| frd_err("column overflow".to_owned()))?;
        let chunk = rest
            .get(off..end)
            .ok_or_else(|| frd_err(format!("truncated col {off}")))?;
        vals.push(parse_finite_f64(chunk)?);
        off = end;
    }
    let arr: [f64; N] = vals
        .try_into()
        .map_err(|_e| frd_err("field count mismatch".to_owned()))?;
    Ok((id, arr))
}

#[derive(Clone, Copy)]
enum FrdBlock {
    None,
    Disp,
    Stress,
}

pub fn parse_calculix_frd(frd_text: &str, case: &StaticFeaCase) -> Result<StaticFeaReport, SimError> {
    case.validate()?;
    let (mut block, mut saw_disp, mut saw_stress) = (FrdBlock::None, false, false);
    let mut disp_map: BTreeMap<usize, [f64; 3]> = BTreeMap::new();
    let mut stress_map: BTreeMap<usize, [f64; 6]> = BTreeMap::new();
    for line in frd_text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("-4") {
            match trimmed.split_whitespace().nth(1).unwrap_or("") {
                "DISP" => {
                    block = FrdBlock::Disp;
                    saw_disp = true;
                }
                "STRESS" => {
                    block = FrdBlock::Stress;
                    saw_stress = true;
                }
                _ => block = FrdBlock::None,
            }
            continue;
        }
        if trimmed.starts_with("-3") || trimmed == "9999" {
            block = FrdBlock::None;
            continue;
        }
        if line.starts_with(" -1") {
            match block {
                FrdBlock::Disp => {
                    let (id, u) = parse_frd_line::<3>(line)?;
                    let idx = id
                        .checked_sub(1)
                        .ok_or_else(|| frd_err("node id < 1".to_owned()))?;
                    let _p = disp_map.insert(idx, u);
                }
                FrdBlock::Stress => {
                    let (id, s) = parse_frd_line::<6>(line)?;
                    let idx = id
                        .checked_sub(1)
                        .ok_or_else(|| frd_err("node id < 1".to_owned()))?;
                    let _p = stress_map.insert(idx, s);
                }
                FrdBlock::None => {}
            }
        }
    }
    if !saw_disp {
        return Err(frd_err("missing DISP block in frd output".to_owned()));
    }
    if !saw_stress {
        return Err(frd_err("missing STRESS block in frd output".to_owned()));
    }
    let mut node_displacements = vec![[0.0; 3]; case.mesh.nodes.len()];
    let mut max_deflection_m = 0.0_f64;
    for (&idx, &u) in &disp_map {
        let slot = node_displacements
            .get_mut(idx)
            .ok_or_else(|| frd_err(format!("DISP node index {idx} out of bounds")))?;
        *slot = u;
        let mag = u[0].hypot(u[1]).hypot(u[2]);
        if mag > max_deflection_m {
            max_deflection_m = mag;
        }
    }
    let mut peak_vm = 0.0_f64;
    for &[sxx, syy, szz, sxy, syz, sxz] in stress_map.values() {
        let vm = von_mises_stress(sxx, syy, szz, sxy, syz, sxz);
        if vm > peak_vm {
            peak_vm = vm;
        }
    }
    let mut tet_vm = Vec::with_capacity(case.mesh.tets.len());
    for tet in &case.mesh.tets {
        let mut avg = [0.0_f64; 6];
        let mut count = 0_u32;
        for &ni in tet {
            if let Some(s) = stress_map.get(&ni) {
                for (dst, &src) in avg.iter_mut().zip(s.iter()) {
                    *dst += src;
                }
                count += 1;
            }
        }
        let vm = if count > 0 {
            let inv = 1.0 / f64::from(count);
            let [s0, s1, s2, s3, s4, s5] = avg;
            von_mises_stress(s0 * inv, s1 * inv, s2 * inv, s3 * inv, s4 * inv, s5 * inv)
        } else {
            0.0
        };
        tet_vm.push(vm);
    }
    Ok(finalize_report(case, "calculix", node_displacements, tet_vm, peak_vm, max_deflection_m))
}
