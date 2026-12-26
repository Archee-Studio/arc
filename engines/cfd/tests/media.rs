use arc_cfd::{Medium, astm_d341_viscosity_cst, fluid, properties};

#[test]
fn industrial_media_respect_physical_bounds_and_viscosity_monotonicity() {
    let liquids = [
        Medium::Water,
        Medium::IsoVg46Oil,
        Medium::IsoVg68Oil,
        Medium::HydraulicOil,
        Medium::DielectricFluid,
    ];
    for medium in Medium::ALL {
        let low = properties(medium, 0.0).unwrap_or_else(|e| panic!("{}: {e}", medium.as_str()));
        let mid = properties(medium, 40.0).unwrap_or_else(|e| panic!("{}: {e}", medium.as_str()));
        let high = properties(medium, 90.0).unwrap_or_else(|e| panic!("{}: {e}", medium.as_str()));
        for pt in [low, mid, high] {
            assert!(pt.density_kg_m3 > 0.0 && pt.density_kg_m3.is_finite());
            assert!(pt.specific_heat_j_kgk > 0.0 && pt.specific_heat_j_kgk.is_finite());
            assert!(pt.viscosity_pa_s > 0.0 && pt.viscosity_pa_s.is_finite());
            assert!(pt.conductivity_w_mk > 0.0 && pt.conductivity_w_mk.is_finite());
            assert!(pt.prandtl() > 0.0 && pt.prandtl().is_finite());
            assert!(
                pt.kinematic_viscosity_m2_s() > 0.0 && pt.kinematic_viscosity_m2_s().is_finite()
            );
        }
        assert!(medium.max_bulk_temp_c() > 0.0);
        let built = fluid(medium, 40.0).unwrap_or_else(|e| panic!("{}: {e}", medium.as_str()));
        assert!(built.conductivity_w_mk.is_some());
        assert!(built.specific_heat_j_kgk.is_some());
    }
    for medium in liquids {
        let mut prev_mu = f64::INFINITY;
        for step in 0..=10 {
            let temp_c = f64::from(step) * 10.0;
            let pt =
                properties(medium, temp_c).unwrap_or_else(|e| panic!("{}: {e}", medium.as_str()));
            assert!(
                pt.viscosity_pa_s < prev_mu,
                "{} viscosity not strictly decreasing at {temp_c} C",
                medium.as_str()
            );
            prev_mu = pt.viscosity_pa_s;
        }
    }
}

#[test]
fn iso_vg_grades_and_astm_d341_match_rated_viscosities() {
    let vg46 = properties(Medium::IsoVg46Oil, 40.0).unwrap_or_else(|e| panic!("{e}"));
    let vg68 = properties(Medium::IsoVg68Oil, 40.0).unwrap_or_else(|e| panic!("{e}"));
    let hyd = properties(Medium::HydraulicOil, 40.0).unwrap_or_else(|e| panic!("{e}"));
    let diel = properties(Medium::DielectricFluid, 40.0).unwrap_or_else(|e| panic!("{e}"));

    assert!((vg46.kinematic_viscosity_m2_s() * 1e6 - 46.0).abs() < 0.05);
    assert!((vg68.kinematic_viscosity_m2_s() * 1e6 - 68.0).abs() < 0.05);
    assert!((hyd.kinematic_viscosity_m2_s() * 1e6 - 32.0).abs() < 0.05);
    assert!((diel.kinematic_viscosity_m2_s() * 1e6 - 10.0).abs() < 0.05);
    assert!(vg68.viscosity_pa_s > vg46.viscosity_pa_s);
    assert!(vg46.viscosity_pa_s > hyd.viscosity_pa_s);
    assert!(hyd.viscosity_pa_s > diel.viscosity_pa_s);

    let nu_40 =
        astm_d341_viscosity_cst(313.15, 9.417993, 3.684441).unwrap_or_else(|e| panic!("{e}"));
    let nu_100 =
        astm_d341_viscosity_cst(373.15, 9.417993, 3.684441).unwrap_or_else(|e| panic!("{e}"));
    assert!((nu_40 - 46.0).abs() < 0.05);
    assert!((nu_100 - 6.8).abs() < 0.05);
    assert!(astm_d341_viscosity_cst(-5.0, 9.4, 3.6).is_err());
    assert!(astm_d341_viscosity_cst(f64::NAN, 9.4, 3.6).is_err());
}
