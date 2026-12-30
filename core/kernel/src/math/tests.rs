use core::f64::consts::PI;

use crate::math::{
    Affine, BlockKind, BltStatus, Dual, IncidenceGraph, Interval, NoiseGen, Tape, blt_decompose,
    newton_solve_1d, shrink_interval_counterexample,
};

fn approx_eq(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn interval_outward_rounding_soundness() {
    let a = Interval::point(0.1);
    let b = Interval::point(0.2);
    assert!(a.is_ok() && b.is_ok());
    let (Ok(a), Ok(b)) = (a, b) else {
        return;
    };
    let sum = a + b;
    assert!(sum.lo() <= 0.3);
    assert!(sum.hi() > 0.3);
    assert!(sum.contains(0.3));

    let one = Interval::point(1.0);
    let three = Interval::point(3.0);
    assert!(one.is_ok() && three.is_ok());
    let (Ok(one), Ok(three)) = (one, three) else {
        return;
    };
    let third = one.try_div(three);
    assert!(third.is_ok());
    if let Ok(t) = third {
        assert!(t.lo() < 1.0 / 3.0);
        assert!(t.hi() > 1.0 / 3.0);
        let back = t * three;
        assert!(back.contains(1.0));
    }

    let two = Interval::point(2.0);
    if let Ok(two_iv) = two
        && let Ok(rt) = two_iv.sqrt()
    {
        let sq = rt.sqr();
        assert!(sq.contains(2.0));
        assert!(rt.lo() < 2.0_f64.sqrt());
        assert!(rt.hi() > 2.0_f64.sqrt());
    }

    let neg = Interval::new(-1.0, 2.0);
    if let Ok(neg_iv) = neg {
        assert!(neg_iv.sqrt().is_err());
        assert_eq!(neg_iv.sqr().lo(), 0.0);
        assert!(one.try_div(neg_iv).is_err());
    }
}

#[test]
fn affine_cancels_self_and_beats_interval_blowup() {
    let mut noise = NoiseGen::new();
    let id_r = noise.next_id();
    let id_t = noise.next_id();
    assert!(id_r.is_ok() && id_t.is_ok());
    let (Ok(id_r), Ok(id_t)) = (id_r, id_t) else {
        return;
    };

    let shaft_r = Affine::symbol(25.0, 0.05, id_r);
    let clearance = Affine::symbol(0.12, 0.02, id_t);
    assert!(shaft_r.is_ok() && clearance.is_ok());
    let (Ok(shaft_r), Ok(clearance)) = (shaft_r, clearance) else {
        return;
    };

    let diff = shaft_r.sub(&shaft_r);
    let diff_iv = diff.to_interval();
    assert_eq!(diff_iv.lo(), 0.0);
    assert_eq!(diff_iv.hi(), 0.0);
    assert!(diff.terms().is_empty());

    let bore_r = shaft_r.add(&clearance);
    let actual_clearance_aff = bore_r.sub(&shaft_r).to_interval();
    let bore_iv = bore_r.to_interval();
    let shaft_iv = shaft_r.to_interval();
    let actual_clearance_iv = bore_iv - shaft_iv;

    assert!(actual_clearance_aff.width() < 0.041);
    assert!(actual_clearance_iv.width() > 0.139);
    assert!(actual_clearance_aff.contains_interval(clearance.to_interval()));
}

#[test]
fn affine_tolerance_stackup_mul_contains_corners() {
    let mut noise = NoiseGen::new();
    let id_v = noise.next_id();
    let id_i = noise.next_id();
    assert!(id_v.is_ok() && id_i.is_ok());
    let (Ok(id_v), Ok(id_i)) = (id_v, id_i) else {
        return;
    };
    let v = Affine::symbol(28.0, 0.5, id_v);
    let i = Affine::symbol(1.2, 0.05, id_i);
    assert!(v.is_ok() && i.is_ok());
    let (Ok(v), Ok(i)) = (v, i) else {
        return;
    };
    let p = v.mul(&i);
    assert!(p.is_ok());
    if let Ok(power) = p {
        let iv = power.to_interval();
        assert!(iv.contains(27.5 * 1.15));
        assert!(iv.contains(28.5 * 1.25));
        assert!(iv.contains(27.5 * 1.25));
        assert!(iv.contains(28.5 * 1.15));
    }
}

#[test]
fn dual_on_turbopump_shear() {
    let torque = 1200.0;
    let d_shear = |radius: Dual| -> Dual {
        let r3 = radius * radius * radius;
        let num = Dual::constant(2.0 * torque / PI);
        num.try_div(r3).unwrap_or(Dual::constant(0.0))
    };
    let r = 0.025;
    let res = d_shear(Dual::var(r));
    let expected_val = (2.0 * torque) / (PI * r * r * r);
    let expected_der = -3.0 * expected_val / r;
    assert!(approx_eq(res.val, expected_val, 1e-6));
    assert!(approx_eq(res.der, expected_der, 1e-3));
}

#[test]
fn tape_replay_token_and_shrinker() {
    let mut t1 = Tape::new(0x0000_0000_0000_1337);
    let _ = t1.next_u64();
    let _ = t1.next_u64();
    let token = t1.replay_token();
    assert!(token.starts_with("at010_"));

    let restored = Tape::from_replay_token(&token);
    assert!(restored.is_ok());
    if let Ok(mut t2) = restored {
        for _ in 0..8 {
            assert_eq!(t1.next_u64(), t2.next_u64());
        }
    }

    assert!(Tape::from_replay_token("v1_deadbeef").is_err());

    let d0 = Interval::new(0.0, 100.0);
    let d1 = Interval::new(0.0, 50.0);
    assert!(d0.is_ok() && d1.is_ok());
    let (Ok(d0), Ok(d1)) = (d0, d1) else {
        return;
    };
    let shrunk = shrink_interval_counterexample(&[95.0, 40.0], &[d0, d1], 128, |xs| {
        xs.first().copied().unwrap_or(0.0) >= 50.0
    });
    assert!(shrunk.is_ok());
    if let Ok(pt) = shrunk {
        assert!(pt.first().copied().unwrap_or(0.0) >= 50.0);
        assert!(pt.first().copied().unwrap_or(100.0) < 50.001);
        assert_eq!(pt.get(1).copied(), Some(0.0));
    }
}

#[test]
fn blt_decompose_rc_chain_coupled_and_singular_systems() {
    let rc_adj: [&[usize]; 3] = [&[0], &[0, 1], &[1, 2]];
    let rc_graph = IncidenceGraph::from_adj(3, 3, &rc_adj);
    assert!(rc_graph.is_ok());
    if let Ok(g) = rc_graph {
        let blt = blt_decompose(&g);
        assert_eq!(blt.status, BltStatus::Balanced);
        assert_eq!(blt.blocks.len(), 3);
        let order: Vec<usize> = blt
            .blocks
            .iter()
            .filter_map(|b| b.eqs.first().copied())
            .collect();
        assert_eq!(order, vec![0, 1, 2]);
        assert!(blt.blocks.iter().all(|b| b.kind == BlockKind::Scalar));
    }

    let coupled_adj: [&[usize]; 2] = [&[0, 1], &[0, 1]];
    if let Ok(g) = IncidenceGraph::from_adj(2, 2, &coupled_adj) {
        let blt = blt_decompose(&g);
        assert_eq!(blt.status, BltStatus::Balanced);
        assert_eq!(blt.blocks.len(), 1);
        assert_eq!(
            blt.blocks.first().map(|b| b.kind),
            Some(BlockKind::Coupled)
        );
    }

    let under_adj: [&[usize]; 1] = [&[0, 1]];
    if let Ok(g) = IncidenceGraph::from_adj(1, 2, &under_adj) {
        let blt = blt_decompose(&g);
        assert_eq!(blt.status, BltStatus::UnderConstrained);
        assert_eq!(blt.free_vars.len(), 1);
    }

    let over_adj: [&[usize]; 3] = [&[0, 1], &[0, 1], &[0, 1]];
    if let Ok(g) = IncidenceGraph::from_adj(3, 2, &over_adj) {
        let blt = blt_decompose(&g);
        assert_eq!(blt.status, BltStatus::OverConstrained);
        assert_eq!(blt.redundant_eqs.len(), 1);
    }
}

#[test]
fn newton_solve_1d_turbopump_shaft_diameter() {
    let torque = 1200.0;
    let tau_allow = 60.0e6;
    let sol = newton_solve_1d(
        |r: Dual| {
            let r3 = r * r * r;
            Dual::constant(2.0 * torque / PI) - Dual::constant(tau_allow) * r3
        },
        0.005,
        0.1,
        1e-12,
        50,
    );
    assert!(sol.is_ok());
    if let Ok(res) = sol {
        let expected = (2.0 * torque / (PI * tau_allow)).cbrt();
        assert!(approx_eq(res.root, expected, 1e-11));
        assert!(res.iterations <= 15);
    }

    let bad = newton_solve_1d(|x: Dual| x * x + Dual::constant(1.0), -1.0, 1.0, 1e-9, 20);
    assert!(bad.is_err());
}

#[test]
fn blt_csr_validation() {
    let csr = IncidenceGraph::from_csr(3, 3, vec![0, 1, 3, 5], vec![0, 0, 1, 1, 2]);
    assert!(csr.is_ok());
    if let Ok(g) = csr {
        assert_eq!(blt_decompose(&g).status, BltStatus::Balanced);
    }
    assert!(IncidenceGraph::from_csr(2, 2, vec![0, 2, 1], vec![0, 1]).is_err());
    assert!(IncidenceGraph::from_csr(1, 2, vec![0, 1], vec![5]).is_err());
}
