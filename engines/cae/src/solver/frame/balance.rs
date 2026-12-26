use std::collections::BTreeMap;

use crate::parts::{Frame, Id};

use super::skyline::{cross3, norm3};

pub(super) fn sum_vec3(iter: impl Iterator<Item = [f64; 3]>) -> [f64; 3] {
    let mut total = [0.0; 3];
    for v in iter {
        total[0] += v[0];
        total[1] += v[1];
        total[2] += v[2];
    }
    total
}

pub(super) struct Balance {
    pub(super) applied_n: [f64; 3],
    pub(super) force_scale: f64,
    pub(super) moment_scale: f64,
    pub(super) error: f64,
}

pub(super) fn check_equilibrium(
    frame: &Frame,
    loads: &[crate::parts::NodalLoad],
    reactions: &BTreeMap<usize, [f64; 6]>,
) -> Balance {
    let applied_n = sum_vec3(loads.iter().map(|l| l.force_n));
    let applied_norm = norm3(applied_n);
    let reaction_sum = sum_vec3(reactions.values().map(|r| [r[0], r[1], r[2]]));
    let resultant = norm3([
        applied_n[0] + reaction_sum[0],
        applied_n[1] + reaction_sum[1],
        applied_n[2] + reaction_sum[2],
    ]);
    let reaction_norm: f64 = reactions.values().map(|r| norm3([r[0], r[1], r[2]])).sum();
    let force_scale = applied_norm.max(reaction_norm).max(1.0);
    let force_error = resultant / force_scale;
    let node_pos: BTreeMap<&Id, [f64; 3]> = frame.nodes.iter().map(|n| (&n.id, n.at())).collect();
    let mut moment_applied = [0.0; 3];
    let mut moment_applied_norm = 0.0_f64;
    for load in loads {
        let pos = node_pos.get(&load.node).copied().unwrap_or([0.0; 3]);
        let rxf = cross3(pos, load.force_n);
        let contrib = [
            rxf[0] + load.moment_nm[0],
            rxf[1] + load.moment_nm[1],
            rxf[2] + load.moment_nm[2],
        ];
        moment_applied[0] += contrib[0];
        moment_applied[1] += contrib[1];
        moment_applied[2] += contrib[2];
        moment_applied_norm += norm3(contrib);
    }
    let mut moment_reaction = [0.0; 3];
    let mut moment_reaction_norm = 0.0_f64;
    for (&idx, &wrench) in reactions {
        let pos = frame.nodes.get(idx).map_or([0.0; 3], |n| n.at());
        let f = [wrench[0], wrench[1], wrench[2]];
        let m = [wrench[3], wrench[4], wrench[5]];
        let rxf = cross3(pos, f);
        let contrib = [rxf[0] + m[0], rxf[1] + m[1], rxf[2] + m[2]];
        moment_reaction[0] += contrib[0];
        moment_reaction[1] += contrib[1];
        moment_reaction[2] += contrib[2];
        moment_reaction_norm += norm3(contrib);
    }
    let char_len = frame
        .nodes
        .iter()
        .map(|n| norm3(n.at()))
        .fold(0.0_f64, f64::max);
    let moment_scale = moment_applied_norm
        .max(moment_reaction_norm)
        .max(char_len * force_scale)
        .max(1.0);
    let moment_residual = norm3([
        moment_applied[0] + moment_reaction[0],
        moment_applied[1] + moment_reaction[1],
        moment_applied[2] + moment_reaction[2],
    ]);
    let moment_error = moment_residual / moment_scale;
    Balance {
        applied_n,
        force_scale: applied_norm.max(1.0),
        moment_scale,
        error: force_error.max(moment_error),
    }
}
