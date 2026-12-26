use std::f64::consts::PI;

use super::{
    PointMass, attach_point_masses, attach_point_masses_lumped, campbell_check, harmonic_frf_sweep,
    modal_participation_force,
};
use crate::modal::{ModalError, solve_generalized_eigen};

fn close(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: expected {expected}, got {actual} (diff {})",
        (actual - expected).abs()
    );
}

#[test]
fn point_mass_shifts_sdof_and_3d_modal_frequencies_exactly() {
    let mut mass = vec![2.0, 0.0, 0.0, 3.0];
    let pms = [
        PointMass {
            node_idx: 0,
            mass_kg: 1.5,
            inertia_diag: [0.0, 0.0, 0.0],
        },
        PointMass {
            node_idx: 1,
            mass_kg: 0.5,
            inertia_diag: [0.0, 0.0, 0.0],
        },
    ];
    let res = attach_point_masses(2, 1, &mut mass, &pms);
    assert!(res.is_ok());
    close(mass.first().copied().unwrap_or(0.0), 3.5, 1e-15, "m00");
    close(mass.get(3).copied().unwrap_or(0.0), 3.5, 1e-15, "m11");

    let k = vec![1000.0];
    let mut m_base = vec![1.0];
    let pm = [PointMass {
        node_idx: 0,
        mass_kg: 3.0,
        inertia_diag: [0.2, 0.3, 0.4],
    }];
    assert!(attach_point_masses(1, 1, &mut m_base, &pm).is_ok());
    let modal = solve_generalized_eigen(1, &k, &m_base);
    assert!(modal.is_ok());
    if let Ok(sol) = modal {
        let f_exact = (1000.0_f64 / 4.0).sqrt() / (2.0 * PI);
        close(
            sol.frequencies_hz.first().copied().unwrap_or(0.0),
            f_exact,
            1e-12,
            "sdof_with_point_mass",
        );
    }

    let mut diag6 = vec![1.0; 12];
    let pm6 = [PointMass {
        node_idx: 1,
        mass_kg: 2.5,
        inertia_diag: [0.1, 0.2, 0.3],
    }];
    assert!(attach_point_masses_lumped(2, 6, &mut diag6, &pm6).is_ok());
    close(diag6.get(6).copied().unwrap_or(0.0), 3.5, 1e-15, "ux");
    close(diag6.get(7).copied().unwrap_or(0.0), 3.5, 1e-15, "uy");
    close(diag6.get(8).copied().unwrap_or(0.0), 3.5, 1e-15, "uz");
    close(diag6.get(9).copied().unwrap_or(0.0), 1.1, 1e-15, "ixx");
    close(diag6.get(10).copied().unwrap_or(0.0), 1.2, 1e-15, "iyy");
    close(diag6.get(11).copied().unwrap_or(0.0), 1.3, 1e-15, "izz");

    let bad = attach_point_masses_lumped(
        2,
        6,
        &mut diag6,
        &[PointMass {
            node_idx: 2,
            mass_kg: 1.0,
            inertia_diag: [0.0; 3],
        }],
    );
    assert!(matches!(bad, Err(ModalError::InvalidParameter(_))));
}

#[test]
fn sdof_harmonic_frf_matches_exact_q_and_phase() {
    let f_n = 50.0_f64;
    let zeta = 0.025_f64;
    let force = 12.0_f64;
    let wn = 2.0 * PI * f_n;
    let h0 = force / (wn * wn);
    let q_exact = 1.0 / (2.0 * zeta);

    let dc_res = harmonic_frf_sweep(&[f_n], zeta, &[force], 0.0, 0.0, 1);
    assert!(dc_res.is_ok());
    if let Ok(dc) = dc_res {
        close(
            dc.magnitude.first().copied().unwrap_or(0.0),
            h0,
            1e-15,
            "dc_mag",
        );
        close(
            dc.phase_rad.first().copied().unwrap_or(9.0),
            0.0,
            1e-15,
            "dc_phase",
        );
    }

    let at_res = harmonic_frf_sweep(&[f_n], zeta, &[force], f_n, f_n, 1);
    assert!(at_res.is_ok());
    if let Ok(res) = at_res {
        let mag = res.magnitude.first().copied().unwrap_or(0.0);
        let phase = res.phase_rad.first().copied().unwrap_or(0.0);
        close(mag / h0, q_exact, 1e-12, "q_amplification");
        close(res.quality_factor_q, q_exact, 1e-15, "reported_q");
        close(phase, -PI / 2.0, 1e-13, "resonance_phase");
        close(
            res.real.first().copied().unwrap_or(1.0),
            0.0,
            1e-15,
            "resonance_re",
        );
    }

    let sweep_res = harmonic_frf_sweep(&[f_n], zeta, &[force], 1.0, 120.0, 1191);
    assert!(sweep_res.is_ok());
    if let Ok(sweep) = sweep_res {
        close(sweep.peak_freq_hz, f_n, 0.15, "peak_freq_near_fn");
        let last_phase = sweep.phase_rad.last().copied().unwrap_or(0.0);
        assert!(last_phase < -2.9 && last_phase > -PI);
    }
}

#[test]
fn multi_mode_frf_unroll4_matches_remainder_tail_and_direct_sum() {
    let modes = [18.0, 37.5, 64.0, 91.2, 125.0, 162.4, 211.0];
    let forces = [1.5, -0.8, 2.1, 0.4, -1.2, 0.7, 0.9];
    let zeta = 0.04;
    let res = harmonic_frf_sweep(&modes, zeta, &forces, 5.0, 250.0, 50);
    assert!(res.is_ok());
    if let Ok(sweep) = res {
        for (k, &f_hz) in sweep.freqs_hz.iter().enumerate() {
            let w = 2.0 * PI * f_hz;
            let mut re = 0.0_f64;
            let mut im = 0.0_f64;
            for (&fn_hz, &q) in modes.iter().zip(forces.iter()) {
                let wi = 2.0 * PI * fn_hz;
                let dr = wi * wi - w * w;
                let di = 2.0 * zeta * wi * w;
                let den = dr * dr + di * di;
                re += q * dr / den;
                im -= q * di / den;
            }
            let mag = re.hypot(im);
            let rel_err = (sweep.magnitude.get(k).copied().unwrap_or(0.0) - mag).abs() / mag;
            assert!(rel_err < 1e-13, "point {k}: rel_err={rel_err}");
            close(
                sweep.phase_rad.get(k).copied().unwrap_or(0.0),
                im.atan2(re),
                1e-13,
                "phase",
            );
        }
    }

    let proj = modal_participation_force(
        &[vec![0.5, -0.5, 1.0], vec![1.0, 2.0, 0.0]],
        &[10.0, 4.0, 3.0],
    );
    assert!(proj.is_ok());
    if let Ok(q) = proj {
        close(q.first().copied().unwrap_or(0.0), 6.0, 1e-15, "q0");
        close(q.get(1).copied().unwrap_or(0.0), 18.0, 1e-15, "q1");
    }
}

#[test]
fn quadcopter_72_6_and_90_hz_campbell_check() {
    let modes = [72.6, 90.0];
    let harmonics = [1.0, 2.0];

    let hit_72 = campbell_check(&modes, 4356.0, &harmonics, 15.0);
    assert!(hit_72.is_ok());
    if let Ok(rep) = hit_72 {
        assert!(!rep.passes);
        close(rep.min_margin_pct, 0.0, 1e-12, "exact_72_6_crossing");
        if let Some(worst) = rep.worst_crossing {
            assert_eq!(worst.mode_index, 0);
            close(worst.critical_rpm, 4356.0, 1e-10, "crit_rpm_1p_72_6");
        }
    }

    let hit_90_2p = campbell_check(&modes, 2700.0, &harmonics, 15.0);
    assert!(hit_90_2p.is_ok());
    if let Ok(rep) = hit_90_2p {
        assert!(!rep.passes);
        close(rep.min_margin_pct, 0.0, 1e-12, "exact_90_2p_crossing");
        if let Some(worst) = rep.worst_crossing {
            assert_eq!(worst.mode_index, 1);
            close(worst.harmonic, 2.0, 1e-15, "harmonic_2p");
            close(worst.excitation_hz, 90.0, 1e-12, "exc_90_hz");
            close(worst.critical_rpm, 2700.0, 1e-10, "crit_rpm_2p_90");
        }
    }

    let safe_cruise = campbell_check(&modes, 6600.0, &[1.0], 20.0);
    assert!(safe_cruise.is_ok());
    if let Ok(rep) = safe_cruise {
        assert!(rep.passes);
        close(
            rep.min_margin_pct,
            (110.0 - 90.0) / 90.0 * 100.0,
            1e-10,
            "safe_margin",
        );
    }

    let bad = campbell_check(&[], 5000.0, &[1.0], 10.0);
    assert!(matches!(bad, Err(ModalError::EmptySystem)));
}
