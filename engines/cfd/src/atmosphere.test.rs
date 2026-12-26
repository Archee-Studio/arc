use core::f64::consts::PI;

use super::{
    EARTH_RADIUS_M, RadiativeEnv, aerodynamic_point, orbital_radiative_equilibrium,
    standard_atmosphere_1976,
};

fn assert_rel(actual: f64, expected: f64, rel_tol: f64, label: &str) {
    let scale = expected.abs().max(1e-12);
    let rel = (actual - expected).abs() / scale;
    assert!(
        rel <= rel_tol,
        "{label}: actual={actual:.6}, expected={expected:.6}, rel={rel:.3e} > {rel_tol:.3e}"
    );
}

fn geometric_from_geopotential(h_m: f64) -> f64 {
    EARTH_RADIUS_M * h_m / (EARTH_RADIUS_M - h_m)
}

#[test]
fn us_standard_atmosphere_1976_table_points() {
    let s0 = standard_atmosphere_1976(0.0);
    assert!(s0.is_ok());
    if let Ok(a) = s0 {
        assert_rel(a.temperature_k, 288.15, 1e-4, "T@0");
        assert_rel(a.pressure_pa, 101_325.0, 1e-4, "P@0");
        assert_rel(a.density_kg_m3, 1.2250, 1e-3, "rho@0");
        assert_rel(a.speed_of_sound_m_s, 340.294, 1e-3, "a@0");
        assert_rel(a.dynamic_viscosity_pa_s, 1.7894e-5, 1e-3, "mu@0");
    }

    let z11 = geometric_from_geopotential(11_000.0);
    let s11 = standard_atmosphere_1976(z11);
    assert!(s11.is_ok());
    if let Ok(a) = s11 {
        assert_rel(a.temperature_k, 216.65, 1e-4, "T@11km");
        assert_rel(a.pressure_pa, 22_632.0, 1e-3, "P@11km");
    }

    let z20 = geometric_from_geopotential(20_000.0);
    let s20 = standard_atmosphere_1976(z20);
    assert!(s20.is_ok());
    if let Ok(a) = s20 {
        assert_rel(a.temperature_k, 216.65, 1e-4, "T@20km");
        assert_rel(a.pressure_pa, 5_474.9, 1e-3, "P@20km");
    }

    let z50 = geometric_from_geopotential(50_000.0);
    let s50 = standard_atmosphere_1976(z50);
    assert!(s50.is_ok());
    if let Ok(a) = s50 {
        assert_rel(a.temperature_k, 270.65, 1e-4, "T@50km");
        assert_rel(a.pressure_pa, 75.945, 1e-3, "P@50km");
    }

    let s86 = standard_atmosphere_1976(86_000.0);
    assert!(s86.is_ok());
    if let Ok(a) = s86 {
        assert_rel(a.geopotential_alt_m, 84_852.05, 1e-4, "H@86km");
        assert_rel(a.temperature_k, 186.95, 1e-3, "T@86km");
    }

    assert!(standard_atmosphere_1976(-10.0).is_err());
    assert!(standard_atmosphere_1976(90_000.0).is_err());
}

#[test]
fn aerodynamic_point_mach_qbar_and_reynolds() {
    let pt = aerodynamic_point(11_000.0, 250.0, 2.0);
    assert!(pt.is_ok());
    if let Ok(p) = pt {
        let expected_mach = 250.0 / p.atmosphere.speed_of_sound_m_s;
        assert_rel(p.mach, expected_mach, 1e-9, "mach");
        assert_rel(
            p.dynamic_pressure_pa,
            0.5 * p.atmosphere.density_kg_m3 * 250.0 * 250.0,
            1e-9,
            "qbar",
        );
        assert!(p.stagnation_temp_k > p.atmosphere.temperature_k);
        assert!(p.recovery_temp_k <= p.stagnation_temp_k);
        assert!(p.reynolds_number > 1e6);
        assert!(p.convective_h_w_m2_k > 0.0);
    }
}

#[test]
fn leo_blackbody_sphere_equilibrium() {
    let radius = 0.5_f64;
    let env = RadiativeEnv {
        solar_flux_w_m2: 1_361.0,
        albedo_flux_w_m2: 0.0,
        earth_ir_w_m2: 0.0,
        internal_power_w: 0.0,
        absorptivity: 1.0,
        emissivity: 1.0,
        projected_area_m2: PI * radius * radius,
        radiating_area_m2: 4.0 * PI * radius * radius,
    };
    let eq = orbital_radiative_equilibrium(&env);
    assert!(eq.is_ok());
    if let Ok(r) = eq {
        assert!(
            (r.equilibrium_temp_k - 278.32).abs() < 0.1,
            "T_eq = {}",
            r.equilibrium_temp_k
        );
        assert_rel(
            r.equilibrium_temp_c,
            r.equilibrium_temp_k - 273.15,
            1e-9,
            "T_c",
        );
    }
}

#[test]
fn cubesat_hot_case_radiative_balance() {
    let env = RadiativeEnv {
        solar_flux_w_m2: 1_414.0,
        albedo_flux_w_m2: 424.0,
        earth_ir_w_m2: 258.0,
        internal_power_w: 8.0,
        absorptivity: 0.85,
        emissivity: 0.90,
        projected_area_m2: 0.03,
        radiating_area_m2: 0.14,
    };
    let eq = orbital_radiative_equilibrium(&env);
    assert!(eq.is_ok());
    if let Ok(r) = eq {
        assert!(r.equilibrium_temp_k > 250.0 && r.equilibrium_temp_k < 360.0);
        assert_rel(
            r.total_heat_in_w,
            r.absorbed_solar_w + r.absorbed_albedo_w + r.absorbed_earth_ir_w + 8.0,
            1e-12,
            "energy sum",
        );
    }
}
