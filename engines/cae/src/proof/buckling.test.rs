use std::f64::consts::PI;

use super::{
    BucklingError, BucklingRegime, ColumnMaterial, ColumnSection, EndCondition, InertiaNode,
    column_buckling, distribute_inertia_relief, inertia_relief_balance, thin_wall_shell_buckling,
};
use crate::proof::equilibrium::{Moment3, PointForce};

fn close(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: expected {expected}, got {actual} (diff {})",
        (actual - expected).abs()
    );
}

#[test]
fn delta_robot_6516k305_carbon_rod_euler_buckling_fos_above_50() {
    let section = ColumnSection::CompositeRod {
        outer_d_m: 0.006_35,
        inner_d_m: 0.0,
    };
    let carbon = ColumnMaterial {
        modulus_pa: 135.0e9,
        yield_strength_pa: 1.2e9,
    };
    let res = column_buckling(section, carbon, 0.28, EndCondition::PinnedPinned, 20.0);
    assert!(res.is_ok());
    if let Ok(rep) = res {
        assert_eq!(rep.regime, BucklingRegime::Euler);
        let d = 0.006_35_f64;
        let inertia = PI * d.powi(4) / 64.0;
        let p_cr = PI * PI * 135.0e9 * inertia / (0.28_f64 * 0.28);
        close(rep.critical_load_n, p_cr, 1e-9, "carbon_p_cr");
        assert!(rep.safety_factor >= 50.0, "fos={}", rep.safety_factor);
        assert!(rep.slenderness_ratio > rep.transition_slenderness);
    }
}

#[test]
fn euler_and_johnson_continuity_and_all_end_conditions() {
    let steel = ColumnMaterial {
        modulus_pa: 200.0e9,
        yield_strength_pa: 250.0e6,
    };
    let solid = ColumnSection::SolidRod { diameter_m: 0.04 };
    let r = 0.04_f64 / 4.0;
    let cc = (2.0 * PI * PI * steel.modulus_pa / steel.yield_strength_pa).sqrt();
    let l_crit = cc * r;

    let euler_side = column_buckling(
        solid,
        steel,
        l_crit * 1.000_001,
        EndCondition::PinnedPinned,
        10_000.0,
    );
    let johnson_side = column_buckling(
        solid,
        steel,
        l_crit * 0.999_999,
        EndCondition::PinnedPinned,
        10_000.0,
    );
    assert!(euler_side.is_ok() && johnson_side.is_ok());
    if let (Ok(eu), Ok(jo)) = (euler_side, johnson_side) {
        assert_eq!(eu.regime, BucklingRegime::Euler);
        assert_eq!(jo.regime, BucklingRegime::Johnson);
        close(eu.critical_stress_pa, 125.0e6, 500.0, "euler_at_cc");
        close(jo.critical_stress_pa, 125.0e6, 500.0, "johnson_at_cc");
        close(eu.critical_load_n, jo.critical_load_n, 1.0, "cc_continuity");
    }

    let cases = [
        (EndCondition::FixedFixed, 0.5),
        (EndCondition::FixedPinned, 0.7),
        (EndCondition::PinnedPinned, 1.0),
        (EndCondition::FixedFree, 2.0),
    ];
    let mut prev_p = f64::INFINITY;
    for (cond, k_expected) in cases {
        close(
            cond.effective_length_factor(),
            k_expected,
            1e-15,
            "k_factor",
        );
        let rep_res = column_buckling(solid, steel, 2.0, cond, 1000.0);
        assert!(rep_res.is_ok());
        if let Ok(rep) = rep_res {
            assert!(rep.critical_load_n < prev_p);
            prev_p = rep.critical_load_n;
        }
    }

    let hollow = ColumnSection::HollowTube {
        outer_d_m: 0.05,
        inner_d_m: 0.04,
    };
    let rect_box = ColumnSection::RectangularBox {
        outer_w_m: 0.06,
        outer_h_m: 0.04,
        inner_w_m: 0.052,
        inner_h_m: 0.032,
    };
    let h_res = column_buckling(hollow, steel, 2.5, EndCondition::PinnedPinned, 1500.0);
    let b_res = column_buckling(rect_box, steel, 1.2, EndCondition::FixedPinned, 2500.0);
    assert!(h_res.is_ok() && b_res.is_ok());
    if let (Ok(hr), Ok(br)) = (h_res, b_res) {
        assert_eq!(hr.regime, BucklingRegime::Euler);
        assert_eq!(br.regime, BucklingRegime::Johnson);
        let a_box = 0.06 * 0.04 - 0.052 * 0.032;
        let iy_box = (0.04 * 0.06_f64.powi(3) - 0.032 * 0.052_f64.powi(3)) / 12.0;
        let ix_box = (0.06 * 0.04_f64.powi(3) - 0.052 * 0.032_f64.powi(3)) / 12.0;
        close(br.area_m2, a_box, 1e-15, "box_area");
        close(br.min_inertia_m4, ix_box.min(iy_box), 1e-15, "box_imin");
    }
}

#[test]
fn nasa_sp_8007_thin_wall_shell_buckling_matches_formula() {
    let res = thin_wall_shell_buckling(0.5, 0.005, 70.0e9, 0.33, 500_000.0);
    assert!(res.is_ok());
    if let Ok(rep) = res {
        close(rep.r_over_t, 100.0, 1e-12, "r_over_t");
        let sigma_cl = (70.0e9 / (3.0 * (1.0 - 0.33_f64 * 0.33)).sqrt()) / 100.0;
        let gamma = 1.0 - 0.901 * (1.0 - (-10.0_f64 / 16.0).exp());
        close(rep.classical_stress_pa, sigma_cl, 1e-3, "classical_stress");
        close(rep.knockdown_factor, gamma, 1e-12, "knockdown_sp8007");
        close(
            rep.critical_stress_pa,
            gamma * sigma_cl,
            1e-3,
            "critical_stress",
        );
        close(
            rep.critical_load_n,
            gamma * sigma_cl * (2.0 * PI * 0.5 * 0.005),
            1e-2,
            "critical_load",
        );
        assert!(rep.safety_factor > 1.0);
    }
    let bad = thin_wall_shell_buckling(0.5, 0.5, 70.0e9, 0.33, 100.0);
    assert!(matches!(bad, Err(BucklingError::InvalidParameter(_))));
}

#[test]
fn inertia_relief_balances_unconstrained_spaceframe_below_1e_11() {
    let nodes = [
        InertiaNode {
            position_m: [-0.8, -0.5, 0.0],
            mass_kg: 18.0,
            inertia_diag: [0.4, 0.5, 0.6],
        },
        InertiaNode {
            position_m: [-0.8, 0.5, 0.0],
            mass_kg: 18.0,
            inertia_diag: [0.4, 0.5, 0.6],
        },
        InertiaNode {
            position_m: [0.9, -0.45, 0.1],
            mass_kg: 24.0,
            inertia_diag: [0.8, 0.7, 0.9],
        },
        InertiaNode {
            position_m: [0.9, 0.45, 0.1],
            mass_kg: 24.0,
            inertia_diag: [0.8, 0.7, 0.9],
        },
        InertiaNode {
            position_m: [0.0, 0.0, 0.45],
            mass_kg: 80.0,
            inertia_diag: [4.5, 6.0, 7.5],
        },
        InertiaNode {
            position_m: [0.3, 0.1, -0.15],
            mass_kg: 55.0,
            inertia_diag: [3.2, 4.1, 5.0],
        },
    ];
    let forces = [
        PointForce {
            label: "front_left".to_owned(),
            position_m: [-0.8, -0.5, -0.2],
            force_n: [1200.0, 850.0, 2400.0],
        },
        PointForce {
            label: "front_right".to_owned(),
            position_m: [-0.8, 0.5, -0.2],
            force_n: [1100.0, 950.0, 1800.0],
        },
        PointForce {
            label: "rear_drive".to_owned(),
            position_m: [0.9, -0.45, -0.15],
            force_n: [-3200.0, 620.0, 1500.0],
        },
    ];
    let moments = [Moment3 {
        label: "aero_pitch".to_owned(),
        moment_nm: [120.0, -340.0, 75.0],
    }];

    let dist = distribute_inertia_relief(&nodes, &forces, &moments);
    assert!(dist.is_ok());
    if let Ok(rep) = dist {
        assert_eq!(rep.nodal_loads.len(), nodes.len());
        assert!(
            rep.balance.net_force_norm_n < 1e-11,
            "net_f={}",
            rep.balance.net_force_norm_n
        );
        assert!(
            rep.balance.net_moment_norm_nm < 1e-11,
            "net_m={}",
            rep.balance.net_moment_norm_nm
        );
        let direct = inertia_relief_balance(
            rep.total_mass_kg,
            rep.com_m,
            rep.inertia_com,
            &forces,
            &moments,
        );
        assert!(direct.is_ok());
        if let Ok(drep) = direct {
            assert!(drep.net_force_norm_n < 1e-11);
            assert!(drep.net_moment_norm_nm < 1e-11);
            for (a, b) in rep
                .balance
                .angular_accel_rad_s2
                .iter()
                .zip(drep.angular_accel_rad_s2.iter())
            {
                close(*a, *b, 1e-13, "alpha_match");
            }
        }
    }

    let bad = inertia_relief_balance(
        10.0,
        [0.0; 3],
        [[1.0, 2.0, 0.0], [2.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        &forces,
        &moments,
    );
    assert!(matches!(
        bad,
        Err(BucklingError::NonPositiveDefiniteInertia)
    ));
}
