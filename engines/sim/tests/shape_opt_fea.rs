use arc_kernel::geom::brdf_sdf::ParamBound;
use arc_sim::shape_opt_fea::{FeaOptDesign, check_opt_result_campbell, optimize_shape_tet10};

fn overbuilt_steel_bracket() -> FeaOptDesign {
    FeaOptDesign {
        name: "steel_cantilever_bracket".to_owned(),
        length_m: 0.250,
        params: vec![
            ParamBound {
                name: "width_m".to_owned(),
                value: 0.040,
                min: 0.012,
                max: 0.050,
            },
            ParamBound {
                name: "height_m".to_owned(),
                value: 0.060,
                min: 0.018,
                max: 0.070,
            },
        ],
        rho_kg_m3: 7850.0,
        e_pa: 210e9,
        nu: 0.3,
        load_n: 2_500.0,
        max_vm_pa: 200e6,
        max_disp_m: 0.000_5,
        mesh_nx: 4,
        mesh_ny: 1,
        mesh_nz: 1,
        sdf_grid_n: 16,
    }
}

#[test]
fn brdf_c3d10_cuts_overbuilt_cantilever_mass_over_25_pct() {
    let design = overbuilt_steel_bracket();
    let res = optimize_shape_tet10(&design, 40);
    assert!(res.is_ok(), "unexpected error: {res:?}");
    let Ok(out) = res else { return };

    assert!(
        out.constraints_satisfied,
        "constraints violated: vm={} Pa (max {}), disp={} m (max {})",
        out.final_peak_vm_pa, design.max_vm_pa, out.final_max_disp_m, design.max_disp_m
    );
    assert!(out.safety_factor >= 1.0, "sf={}", out.safety_factor);
    assert!(out.final_mass_kg < out.initial_mass_kg);
    assert!(
        out.mass_reduction_pct > 25.0,
        "expected >25% mass cut, got {:.2}% ({} -> {} kg)",
        out.mass_reduction_pct,
        out.initial_mass_kg,
        out.final_mass_kg
    );
    assert!(out.final_peak_vm_pa <= design.max_vm_pa);
    assert!(out.final_max_disp_m <= design.max_disp_m);
    assert!(out.iterations > 0);
    assert_eq!(out.final_params.len(), 2);

    let crossings_res = check_opt_result_campbell(&design, &out, 1_500.0, &[1, 2], 15.0);
    assert!(crossings_res.is_ok(), "campbell error: {crossings_res:?}");
    let Ok(crossings) = crossings_res else { return };
    assert_eq!(crossings.len(), 2);
    assert!(crossings.iter().all(|c| c.natural_freq_hz > 100.0 && c.safe));
}

#[test]
fn brdf_c3d10_rejects_missing_required_param() {
    let design = FeaOptDesign {
        params: vec![ParamBound {
            name: "width_m".to_owned(),
            value: 0.030,
            min: 0.010,
            max: 0.040,
        }],
        ..overbuilt_steel_bracket()
    };
    let res = optimize_shape_tet10(&design, 5);
    assert!(res.is_err());
}

#[test]
fn brdf_c3d10_hollow_box_rib_reduces_mass_safely() {
    let design = FeaOptDesign {
        name: "hollow_rib_bracket".to_owned(),
        length_m: 0.250,
        params: vec![
            ParamBound {
                name: "width_m".to_owned(),
                value: 0.040,
                min: 0.025,
                max: 0.045,
            },
            ParamBound {
                name: "height_m".to_owned(),
                value: 0.060,
                min: 0.040,
                max: 0.065,
            },
            ParamBound {
                name: "wall_t_m".to_owned(),
                value: 0.008,
                min: 0.004,
                max: 0.010,
            },
        ],
        rho_kg_m3: 7850.0,
        e_pa: 210e9,
        nu: 0.3,
        load_n: 2_500.0,
        max_vm_pa: 200e6,
        max_disp_m: 0.000_5,
        mesh_nx: 2,
        mesh_ny: 1,
        mesh_nz: 1,
        sdf_grid_n: 16,
    };
    let res = optimize_shape_tet10(&design, 12);
    assert!(res.is_ok(), "unexpected error: {res:?}");
    let Ok(out) = res else { return };
    assert!(out.constraints_satisfied);
    assert!(out.safety_factor >= 1.0);
    assert!(out.final_mass_kg < out.initial_mass_kg);
    assert_eq!(out.final_params.len(), 3);
}
