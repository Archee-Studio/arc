use super::SparseLdl;
use crate::solve::{CompiledBranch, NodeSlot};

fn make_branch(from: NodeSlot, to: NodeSlot) -> CompiledBranch {
    CompiledBranch {
        from,
        to,
        l_over_d: 100.0,
        eps_div_37: 1e-4,
        trans_slope: 0.005,
        minor_k: 0.0,
        inv_rho_area: 0.5,
        re_coeff: 5e4,
        dyn_coeff: 500.0,
    }
}

#[test]
fn sparse_ldl_handles_zero_free_nodes() {
    let branches = [make_branch(NodeSlot::Fixed(10.0), NodeSlot::Fixed(0.0))];
    let mut ldl = SparseLdl::build(0, &branches);
    let mut out = Vec::new();
    assert!(ldl.factor_and_solve(&branches, &[1.0], &[10.0], &[], &mut out));
}

#[test]
fn sparse_ldl_matches_parallel_branches_and_tree() {
    let branches = [
        make_branch(NodeSlot::Fixed(100.0), NodeSlot::Free(0)),
        make_branch(NodeSlot::Free(0), NodeSlot::Free(1)),
        make_branch(NodeSlot::Free(0), NodeSlot::Free(1)),
        make_branch(NodeSlot::Free(1), NodeSlot::Free(2)),
        make_branch(NodeSlot::Free(1), NodeSlot::Fixed(0.0)),
    ];
    let slopes = [2.0, 4.0, 1.0, 5.0, 2.5];
    let r_head = [3.0, -1.0, 0.5, 2.0, -0.5];
    let r_bal = [0.2, -0.4, 0.3];
    let mut ldl = SparseLdl::build(3, &branches);
    let mut out = vec![0.0; 3];
    assert!(ldl.factor_and_solve(&branches, &slopes, &r_head, &r_bal, &mut out));
    let mut rhs = r_bal;
    let mut diag = [0.0; 3];
    let mut s = [[0.0; 3]; 3];
    for (idx, b) in branches.iter().enumerate() {
        let g = 1.0 / slopes.get(idx).copied().unwrap_or(1.0);
        let rm = r_head.get(idx).copied().unwrap_or(0.0);
        if let NodeSlot::Free(u) = b.from {
            if let Some(d) = diag.get_mut(u) {
                *d += g;
            }
            if let Some(r) = rhs.get_mut(u) {
                *r -= g * rm;
            }
        }
        if let NodeSlot::Free(v) = b.to {
            if let Some(d) = diag.get_mut(v) {
                *d += g;
            }
            if let Some(r) = rhs.get_mut(v) {
                *r += g * rm;
            }
        }
        if let NodeSlot::Free(u) = b.from
            && let NodeSlot::Free(v) = b.to
        {
            if let Some(c) = s.get_mut(u).and_then(|r| r.get_mut(v)) {
                *c -= g;
            }
            if let Some(c) = s.get_mut(v).and_then(|r| r.get_mut(u)) {
                *c -= g;
            }
        }
    }
    for u in 0..3 {
        if let Some(row) = s.get_mut(u)
            && let Some(c) = row.get_mut(u)
        {
            *c = diag.get(u).copied().unwrap_or(0.0);
        }
    }
    for u in 0..3 {
        let mut prod = 0.0;
        for v in 0..3 {
            let coeff = s.get(u).and_then(|r| r.get(v)).copied().unwrap_or(0.0);
            let x = out.get(v).copied().unwrap_or(0.0);
            prod += coeff * x;
        }
        let target = rhs.get(u).copied().unwrap_or(0.0);
        assert!((prod - target).abs() <= 1e-12);
    }
}
