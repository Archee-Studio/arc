use core::f64::consts::PI;

use crate::units::Dims;

use crate::math::{
    Affine, BlockKind, BltStatus, DimInterval, Dual, IncidenceGraph, Interval, NoiseGen,
    SparseDual, StackupTerm, Tape, ToleranceBand, blt_decompose, bonus_tolerance,
    monte_carlo_stackup, newton_solve_1d, rss_stackup, shrink_interval_counterexample,
    sparse_jacobian, virtual_condition, worst_case_stackup,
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
fn dual_and_sparse_jacobian_on_turbopump_shear() {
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

    let jac = sparse_jacobian(3, &[10.0, 1000.0, 2000.0], |vars: &[SparseDual]| {
        let (Some(vin), Some(r1), Some(r2)) = (vars.first(), vars.get(1), vars.get(2)) else {
            return Err(crate::math::MathError::InvalidDimension {
                expected: 3,
                actual: vars.len(),
            });
        };
        let sum_r = r1.add(r2);
        let vout = vin.mul(r2).div(&sum_r)?;
        let curr = vin.div(&sum_r)?;
        Ok(vec![vout, curr])
    });
    assert!(jac.is_ok());
    if let Ok(triplets) = jac {
        assert_eq!(triplets.len(), 6);
        let find = |row: usize, col: u32| -> f64 {
            triplets
                .iter()
                .find(|&&(r_i, c_i, _)| r_i == row && c_i == col)
                .map_or(0.0, |&(_, _, v)| v)
        };
        assert!(approx_eq(find(0, 0), 2.0 / 3.0, 1e-12));
        assert!(approx_eq(find(0, 1), -20.0 / 9000.0, 1e-12));
        assert!(approx_eq(find(0, 2), 10.0 / 9000.0, 1e-12));
        assert!(approx_eq(find(1, 0), 1.0 / 3000.0, 1e-12));
    }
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
fn dim_interval_fracture_toughness_and_csr_validation() {
    let stress = Interval::new(350.0e6, 360.0e6);
    let crack = Interval::new(0.002, 0.0025);
    assert!(stress.is_ok() && crack.is_ok());
    if let (Ok(s_iv), Ok(a_iv)) = (stress, crack) {
        let s = DimInterval::new(s_iv, Dims::PRESSURE);
        let a = DimInterval::new(a_iv, Dims::LENGTH);
        let k_ic = a.sqrt().and_then(|rt| s.checked_mul(rt));
        assert!(k_ic.is_ok());
        if let Ok(k) = k_ic {
            assert_eq!(k.dims, Dims::FRACTURE_TOUGHNESS);
            assert!(k.interval.contains(355.0e6 * 0.002_25_f64.sqrt()));
        }
        assert!(s.checked_add(a).is_err());
    }

    let csr = IncidenceGraph::from_csr(3, 3, vec![0, 1, 3, 5], vec![0, 0, 1, 1, 2]);
    assert!(csr.is_ok());
    if let Ok(g) = csr {
        assert_eq!(blt_decompose(&g).status, BltStatus::Balanced);
    }
    assert!(IncidenceGraph::from_csr(2, 2, vec![0, 2, 1], vec![0, 1]).is_err());
    assert!(IncidenceGraph::from_csr(1, 2, vec![0, 1], vec![5]).is_err());
}

#[test]
fn tolerance_band_constructors_and_validation() {
    let sym = ToleranceBand::symmetric(25.0, 0.05);
    let asym = ToleranceBand::asymmetric(10.0, 0.3, -0.1);
    let lim = ToleranceBand::from_limits(19.8, 20.4);
    assert!(sym.is_ok() && asym.is_ok() && lim.is_ok());
    if let (Ok(s), Ok(a), Ok(l)) = (sym, asym, lim) {
        assert!(approx_eq(s.width(), 0.10, 1e-12));
        assert!(approx_eq(s.midpoint(), 25.0, 1e-12));
        assert!(s.to_interval().contains(24.95));
        assert!(s.to_interval().contains(25.05));
        assert!(s.to_interval().contains(25.0));

        assert!(approx_eq(a.width(), 0.4, 1e-12));
        assert!(approx_eq(a.midpoint(), 10.1, 1e-12));
        assert!(a.to_interval().contains(9.9));
        assert!(a.to_interval().contains(10.3));

        assert!(approx_eq(l.nominal, 20.1, 1e-12));
        assert!(approx_eq(l.width(), 0.6, 1e-12));
        assert!(l.to_interval().contains(19.8));
        assert!(l.to_interval().contains(20.4));
    }

    assert!(ToleranceBand::symmetric(1.0, -0.01).is_err());
    assert!(ToleranceBand::symmetric(f64::NAN, 0.1).is_err());
    assert!(ToleranceBand::symmetric(1.0, f64::INFINITY).is_err());
    assert!(ToleranceBand::asymmetric(1.0, -0.2, 0.1).is_err());
    assert!(ToleranceBand::from_limits(5.0, 4.0).is_err());
    assert!(ToleranceBand::from_limits(f64::NEG_INFINITY, 1.0).is_err());
}

#[test]
fn turbopump_bearing_axial_stackup_wc_rss_and_monte_carlo() {
    let housing = ToleranceBand::symmetric(120.0, 0.08);
    let spacer = ToleranceBand::symmetric(42.0, 0.04);
    let bearing_a = ToleranceBand::asymmetric(28.0, 0.0, -0.05);
    let bearing_b = ToleranceBand::asymmetric(28.0, 0.0, -0.05);
    let shim = ToleranceBand::symmetric(21.75, 0.02);
    assert!(
        housing.is_ok()
            && spacer.is_ok()
            && bearing_a.is_ok()
            && bearing_b.is_ok()
            && shim.is_ok()
    );
    let (Ok(h), Ok(sp), Ok(ba), Ok(bb), Ok(sh)) = (housing, spacer, bearing_a, bearing_b, shim)
    else {
        return;
    };
    let terms = [
        StackupTerm {
            sensitivity: 1.0,
            band: h,
        },
        StackupTerm {
            sensitivity: -1.0,
            band: sp,
        },
        StackupTerm {
            sensitivity: -1.0,
            band: ba,
        },
        StackupTerm {
            sensitivity: -1.0,
            band: bb,
        },
        StackupTerm {
            sensitivity: -1.0,
            band: sh,
        },
    ];

    let wc = worst_case_stackup(&terms);
    let rss = rss_stackup(&terms, 3.0, 1.0);
    let bender = rss_stackup(&terms, 3.0, 1.5);
    let rss_6s = rss_stackup(&terms, 6.0, 1.0);
    assert!(wc.is_ok() && rss.is_ok() && bender.is_ok() && rss_6s.is_ok());
    let (Ok(wc_b), Ok(rss_b), Ok(ben_b), Ok(r6_b)) = (wc, rss, bender, rss_6s) else {
        return;
    };

    assert!(approx_eq(wc_b.midpoint(), 0.30, 1e-9));
    assert!(approx_eq(wc_b.width(), 0.38, 1e-9));
    let wc_iv = wc_b.to_interval();
    assert!(wc_iv.contains(0.11));
    assert!(wc_iv.contains(0.49));

    let expected_rss = (0.08_f64 * 0.08
        + 0.04 * 0.04
        + 0.025 * 0.025
        + 0.025 * 0.025
        + 0.02 * 0.02)
        .sqrt();
    assert!(approx_eq(rss_b.midpoint(), 0.30, 1e-9));
    assert!(approx_eq(rss_b.upper, expected_rss, 1e-9));
    assert!(rss_b.width() < wc_b.width());
    assert!(approx_eq(ben_b.upper, 1.5 * expected_rss, 1e-9));
    assert!(ben_b.width() > rss_b.width() && ben_b.width() < wc_b.width());
    assert!(approx_eq(r6_b.upper, 2.0 * expected_rss, 1e-9));

    let spec = (wc_iv.lo(), wc_iv.hi());
    let r1 = monte_carlo_stackup(&terms, 20_000, 0xA2C0_2026_0001, spec);
    let r2 = monte_carlo_stackup(&terms, 20_000, 0xA2C0_2026_0001, spec);
    assert!(r1.is_ok() && r2.is_ok());
    if let (Ok(rep1), Ok(rep2)) = (r1, r2) {
        assert_eq!(rep1, rep2);
        assert_eq!(rep1.total_samples, 20_000);
        assert_eq!(rep1.in_spec_count, 20_000);
        assert!(approx_eq(rep1.mean, 0.30, 0.005));
        assert!(approx_eq(rep1.std_dev, expected_rss / 3.0, 0.003));
        assert!(rep1.min >= wc_iv.lo() && rep1.max <= wc_iv.hi());
        assert!(rep1.cp > 1.8 && rep1.cp < 2.1);
        assert!(rep1.cpk > 1.7 && rep1.cpk <= rep1.cp);
        assert!(Tape::from_replay_token(&rep1.replay_token).is_ok());
    }

    assert!(monte_carlo_stackup(&terms, 0, 1, spec).is_err());
    assert!(monte_carlo_stackup(&terms, 100, 1, (1.0, 1.0)).is_err());
    assert!(rss_stackup(&terms, 0.0, 1.0).is_err());
    assert!(rss_stackup(&terms, 3.0, -1.0).is_err());
}

#[test]
fn bonus_tolerance_and_virtual_condition_shaft_bore() {
    let bore_mmc = bonus_tolerance(25.00, 25.00, 25.05, true, false);
    let bore_mid = bonus_tolerance(25.03, 25.00, 25.05, true, false);
    let bore_lmc = bonus_tolerance(25.03, 25.00, 25.05, true, true);
    assert!(bore_mmc.is_ok() && bore_mid.is_ok() && bore_lmc.is_ok());
    if let (Ok(m), Ok(mid), Ok(l)) = (bore_mmc, bore_mid, bore_lmc) {
        assert!(approx_eq(m, 0.0, 1e-12));
        assert!(approx_eq(mid, 0.03, 1e-12));
        assert!(approx_eq(l, 0.02, 1e-12));
    }

    let shaft_mmc = bonus_tolerance(24.96, 24.96, 24.92, false, false);
    let shaft_mid = bonus_tolerance(24.935, 24.96, 24.92, false, false);
    let shaft_lmc = bonus_tolerance(24.935, 24.96, 24.92, false, true);
    assert!(shaft_mmc.is_ok() && shaft_mid.is_ok() && shaft_lmc.is_ok());
    if let (Ok(m), Ok(mid), Ok(l)) = (shaft_mmc, shaft_mid, shaft_lmc) {
        assert!(approx_eq(m, 0.0, 1e-12));
        assert!(approx_eq(mid, 0.025, 1e-12));
        assert!(approx_eq(l, 0.015, 1e-12));
    }

    let bore_vc = virtual_condition(25.00, 0.020, true);
    let shaft_vc = virtual_condition(24.96, 0.015, false);
    assert!(bore_vc.is_ok() && shaft_vc.is_ok());
    if let (Ok(bvc), Ok(svc)) = (bore_vc, shaft_vc) {
        assert!(approx_eq(bvc, 24.980, 1e-12));
        assert!(approx_eq(svc, 24.975, 1e-12));
        assert!(bvc > svc);
    }

    assert!(bonus_tolerance(24.999, 25.00, 25.05, true, false).is_err());
    assert!(bonus_tolerance(25.051, 25.00, 25.05, true, false).is_err());
    assert!(bonus_tolerance(24.961, 24.96, 24.92, false, false).is_err());
    assert!(bonus_tolerance(24.919, 24.96, 24.92, false, false).is_err());
    assert!(bonus_tolerance(25.02, 25.05, 25.00, true, false).is_err());
    assert!(bonus_tolerance(24.94, 24.92, 24.96, false, false).is_err());
    assert!(virtual_condition(25.00, -0.01, true).is_err());
    assert!(virtual_condition(f64::NAN, 0.01, true).is_err());
}

#[test]
fn tolerance_edge_cases_empty_and_zero_variance() {
    let empty_wc = worst_case_stackup(&[]);
    let empty_rss = rss_stackup(&[], 3.0, 1.0);
    assert!(empty_wc.is_ok() && empty_rss.is_ok());
    if let (Ok(wc), Ok(rss)) = (empty_wc, empty_rss) {
        assert!(approx_eq(wc.midpoint(), 0.0, 1e-12));
        assert!(approx_eq(wc.width(), 0.0, 1e-12));
        assert!(approx_eq(rss.midpoint(), 0.0, 1e-12));
        assert!(approx_eq(rss.width(), 0.0, 1e-12));
    }

    let exact = ToleranceBand::symmetric(10.0, 0.0);
    assert!(exact.is_ok());
    if let Ok(band) = exact {
        let terms = [StackupTerm {
            sensitivity: 1.0,
            band,
        }];
        let mc = monte_carlo_stackup(&terms, 10, 42, (9.0, 11.0));
        assert!(mc.is_ok());
        if let Ok(rep) = mc {
            assert!(approx_eq(rep.mean, 10.0, 1e-12));
            assert!(approx_eq(rep.std_dev, 0.0, 1e-12));
            assert_eq!(rep.cp, f64::INFINITY);
            assert_eq!(rep.cpk, f64::INFINITY);
        }
    }
}
