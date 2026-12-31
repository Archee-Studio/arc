use std::collections::BTreeMap;
use std::f64::consts::PI;

use arc_kernel::physics::cavity::{CavityMesh, CavityPort};
use arc_sim::c3d10::{
    C3D10DeckSpec, DeckStep, PreTensionSection, emit_c3d10_multistep_inp, tet4_to_tet10,
};
use arc_sim::fastener::{
    BoltJointSpec, EngagementKind, SurfaceRoughness, embedding_loss_um, evaluate_vdi2230_joint,
};
use arc_sim::fatigue::{
    Din743NotchSpec, FkmMaterialKind, evaluate_din743_shaft, evaluate_iso281_life,
    fkm_haigh_factor, fkm_mean_stress_sensitivity, fkm_static_utilization,
    mineral_oil_iso_vg46_cst, skf_catalog_bearing,
};
use arc_sim::thermal_contact::{
    BoltContactDeckSpec, ContactPairSpec, CoupledThermalSpec, ElementFace, FilmBc, FixedTempBc,
    ThermalCylinderSpec, ThermalMaterial, annular_fin_tip_temp_k, certify_coupled_thermal,
    emit_bolt_contact_inp, emit_coupled_thermal_decks, integrate_film_heat_outflow_w,
    parse_calculix_dat_rfl_totals, parse_calculix_frd_ndtemp,
    timoshenko_goodier_thermal_cylinder,
};
use arc_sim::{ElasticMaterial, FixedConstraint, NodalLoad, TetMesh3D};

fn box_cavity(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> CavityMesh {
    let vertices = vec![
        [x0, y0, z0],
        [x1, y0, z0],
        [x1, y1, z0],
        [x0, y1, z0],
        [x0, y0, z1],
        [x1, y0, z1],
        [x1, y1, z1],
        [x0, y1, z1],
    ];
    let faces = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    CavityMesh { vertices, faces }
}

fn stepped_sump_cavity() -> CavityMesh {
    let vertices = vec![
        [0.0, 0.0, 0.0],
        [0.2, 0.0, 0.0],
        [0.2, 0.1, 0.0],
        [0.0, 0.1, 0.0],
        [0.0, 0.0, 0.05],
        [0.1, 0.0, 0.05],
        [0.1, 0.1, 0.05],
        [0.0, 0.1, 0.05],
        [0.2, 0.0, 0.05],
        [0.2, 0.1, 0.05],
        [0.1, 0.0, 0.10],
        [0.2, 0.0, 0.10],
        [0.2, 0.1, 0.10],
        [0.1, 0.1, 0.10],
    ];
    let faces = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [10, 11, 12],
        [10, 12, 13],
        [0, 1, 8],
        [0, 8, 5],
        [0, 5, 4],
        [5, 8, 11],
        [5, 11, 10],
        [2, 3, 7],
        [2, 7, 6],
        [2, 6, 9],
        [6, 13, 12],
        [6, 12, 9],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 9],
        [1, 9, 8],
        [8, 9, 12],
        [8, 12, 11],
        [5, 10, 13],
        [5, 13, 6],
    ];
    CavityMesh { vertices, faces }
}

fn cylinder_cavity(radius: f64, height: f64, segs: usize) -> CavityMesh {
    let mut vertices = Vec::with_capacity(2 * segs + 2);
    vertices.push([0.0, 0.0, 0.0]);
    vertices.push([0.0, 0.0, height]);
    for i in 0..segs {
        let th = 2.0 * PI * f64::from(u32::try_from(i).unwrap_or(0))
            / f64::from(u32::try_from(segs).unwrap_or(1));
        vertices.push([radius * th.cos(), radius * th.sin(), 0.0]);
    }
    for i in 0..segs {
        let th = 2.0 * PI * f64::from(u32::try_from(i).unwrap_or(0))
            / f64::from(u32::try_from(segs).unwrap_or(1));
        vertices.push([radius * th.cos(), radius * th.sin(), height]);
    }
    let mut faces = Vec::with_capacity(4 * segs);
    for i in 0..segs {
        let next = (i + 1) % segs;
        let b0 = 2 + i;
        let b1 = 2 + next;
        let t0 = 2 + segs + i;
        let t1 = 2 + segs + next;
        faces.push([0, b1, b0]);
        faces.push([1, t0, t1]);
        faces.push([b0, b1, t1]);
        faces.push([b0, t1, t0]);
    }
    CavityMesh { vertices, faces }
}

fn sphere_cavity(radius: f64, stacks: usize, slices: usize) -> CavityMesh {
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    vertices.push([0.0, 0.0, -radius]);
    for i in 1..stacks {
        let phi = -0.5 * PI
            + PI * f64::from(u32::try_from(i).unwrap_or(0))
                / f64::from(u32::try_from(stacks).unwrap_or(1));
        let z = radius * phi.sin();
        let r = radius * phi.cos();
        for j in 0..slices {
            let th = 2.0 * PI * f64::from(u32::try_from(j).unwrap_or(0))
                / f64::from(u32::try_from(slices).unwrap_or(1));
            vertices.push([r * th.cos(), r * th.sin(), z]);
        }
    }
    let top_idx = vertices.len();
    vertices.push([0.0, 0.0, radius]);
    for j in 0..slices {
        let next = (j + 1) % slices;
        faces.push([0, 1 + next, 1 + j]);
    }
    for i in 0..(stacks - 2) {
        let row0 = 1 + i * slices;
        let row1 = row0 + slices;
        for j in 0..slices {
            let next = (j + 1) % slices;
            faces.push([row0 + j, row0 + next, row1 + next]);
            faces.push([row0 + j, row1 + next, row1 + j]);
        }
    }
    let last_row = 1 + (stacks - 2) * slices;
    for j in 0..slices {
        let next = (j + 1) % slices;
        faces.push([last_row + j, last_row + next, top_idx]);
    }
    CavityMesh { vertices, faces }
}

#[test]
fn cavity_exact_volume_newton_and_connectivity() {
    let cyl = cylinder_cavity(0.05, 0.12, 64);
    let total_exact = PI * 0.05_f64 * 0.05 * 0.12;
    let total_got = cyl.signed_volume();
    assert!(total_got.is_ok());
    let Ok(tv) = total_got else { return };
    assert!((tv - total_exact).abs() / total_exact < 2e-3);

    let s = cyl.slice_below_level([0.0, 0.0, -1.0], 0.04, 870.0, 9.80665);
    assert!(s.is_ok());
    let Ok(sr) = s else { return };
    let v_expect = PI * 0.05_f64 * 0.05 * 0.04;
    assert!((sr.volume - v_expect).abs() / v_expect < 2e-3);
    assert!((sr.free_surface_area - PI * 0.05 * 0.05).abs() / (PI * 0.05 * 0.05) < 2e-3);
    assert!((sr.centroid[2] - 0.02).abs() < 1e-4);
    assert!(sr.hydrostatic_force[2] < 0.0);

    let inv = cyl.solve_level_for_volume([0.0, 0.0, -1.0], 0.65 * tv, 870.0, 9.80665);
    assert!(inv.is_ok());
    let Ok(ir) = inv else { return };
    assert!((ir.level - 0.65 * 0.12).abs() < 1e-9);
    assert!((ir.volume - 0.65 * tv).abs() / tv < 1e-10);

    let sph = sphere_cavity(0.04, 64, 96);
    let r = 0.04_f64;
    let h = 0.03_f64;
    let cap_exact = PI * h * h * (3.0 * r - h) / 3.0;
    let cap_got = sph.slice_below_level([0.0, 0.0, -1.0], -r + h, 1000.0, 9.80665);
    assert!(cap_got.is_ok());
    let Ok(cr) = cap_got else { return };
    assert!((cr.volume - cap_exact).abs() / cap_exact < 2e-3);

    let sump = stepped_sump_cavity();
    let v_low = sump.slice_below_level([0.0, 0.0, -1.0], 0.05, 870.0, 9.80665);
    assert!(v_low.is_ok());
    let Ok(vl) = v_low else { return };
    assert!((vl.volume - 0.2 * 0.1 * 0.05).abs() < 1e-9);
    let v_mid = sump.slice_below_level([0.0, 0.0, -1.0], 0.075, 870.0, 9.80665);
    assert!(v_mid.is_ok());
    let Ok(vm) = v_mid else { return };
    assert!((vm.volume - (0.2 * 0.1 * 0.05 + 0.1 * 0.1 * 0.025)).abs() < 1e-9);
    assert!((vm.free_surface_area - 0.1 * 0.1).abs() < 1e-9);

    let b = box_cavity(0.0, 0.0, 0.0, 0.1, 0.1, 0.1);
    let rep = b.analyze_void_connectivity(
        [0.0, 0.0, -1.0],
        [8, 8, 8],
        0.002,
        0.02,
        0.08,
        &[
            CavityPort { name: "drain".to_owned(), position: [0.05, 0.05, 0.01] },
            CavityPort { name: "vent".to_owned(), position: [0.05, 0.05, 0.09] },
        ],
    );
    assert!(rep.is_ok());
    let Ok(vr) = rep else { return };
    assert_eq!(vr.components, 1);
    assert!((vr.drain_dead_pool_volume - 0.1 * 0.1 * 0.02).abs() < 1e-9);
    assert_eq!(vr.port_components.len(), 2);
}

#[test]
fn thermal_contact_decks_and_timoshenko_goodier_oracle() {
    let lin = TetMesh3D::make_box_tet_mesh(0.05, 0.02, 0.02, 2, 1, 1);
    assert!(lin.is_ok());
    let Ok(lin) = lin else { return };
    let mesh10 = tet4_to_tet10(&lin.nodes, &lin.tets);
    assert!(mesh10.is_ok());
    let Ok(mesh10) = mesh10 else { return };

    let spec = C3D10DeckSpec {
        name: "r42_elem_surface_pretension".to_owned(),
        mesh: mesh10.clone(),
        material: ElasticMaterial {
            name: "SS304".to_owned(),
            youngs_modulus_pa: 193e9,
            poisson_ratio: 0.29,
            yield_strength_pa: 215e6,
            density_kg_m3: 8000.0,
        },
        fixed: vec![FixedConstraint { node_index: 0, fix_x: true, fix_y: true, fix_z: true }],
        steps: vec![DeckStep::PreTension {
            section: PreTensionSection {
                name: "BOLT_M6".to_owned(),
                node_indices: vec![0, 1, 2, 3],
                axis: [0.0, 0.0, 1.0],
                preload_n: 8500.0,
                lock_after_step: true,
            },
        }],
    };
    let pt_inp = emit_c3d10_multistep_inp(&spec);
    assert!(pt_inp.is_ok());
    let Ok(pt_inp) = pt_inp else { return };
    assert!(pt_inp.contains("*SURFACE, TYPE=ELEMENT, NAME=BOLT_M6_S"));
    assert!(!pt_inp.contains("*SURFACE, TYPE=NODE"));

    let th_spec = CoupledThermalSpec {
        name: "stirling_cyl".to_owned(),
        mesh: mesh10.clone(),
        material: ThermalMaterial {
            name: "SS304".to_owned(),
            conductivity_w_mk: 16.0,
            youngs_modulus_pa: 193e9,
            poisson_ratio: 0.29,
            thermal_expansion_per_k: 1.73e-5,
            density_kg_m3: 8000.0,
            ref_temp_k: 293.15,
        },
        fixed_temps: vec![FixedTempBc {
            name: "HOT_END_N".to_owned(),
            node_indices: vec![0, 1],
            temp_k: 973.15,
        }],
        film_bcs: vec![FilmBc {
            name: "FIN_S".to_owned(),
            faces: vec![ElementFace { elem_index: 0, face_id: 1 }],
            sink_temp_k: 323.15,
            h_w_m2k: 35.0,
        }],
        struct_fixed: vec![FixedConstraint { node_index: 0, fix_x: true, fix_y: true, fix_z: true }],
        struct_loads: vec![NodalLoad { node_index: 1, force_n: [0.0, 0.0, 0.0] }],
    };
    let decks = emit_coupled_thermal_decks(&th_spec);
    assert!(decks.is_ok());
    let Ok((th_inp, st_inp)) = decks else { return };
    assert!(th_inp.contains("*ELEMENT, TYPE=DC3D10, ELSET=EALL"));
    assert!(th_inp.contains("*HEAT TRANSFER, STEADY STATE"));
    assert!(th_inp.contains("HOT_END_N, 11, 11, 9.731500000000e2"));
    assert!(th_inp.contains("*FILM\n1, F1, 3.231500000000e2, 3.500000000000e1"));
    assert!(st_inp.contains("*EXPANSION, TYPE=ISO, ZERO=2.931500000000e2"));
    assert!(st_inp.contains("*TEMPERATURE, FILE=stirling_cyl_thermal.frd"));

    let bc_spec = BoltContactDeckSpec {
        name: "flange_contact".to_owned(),
        mesh: mesh10.clone(),
        material: spec.material.clone(),
        fixed: spec.fixed.clone(),
        bolt_cut_name: "BOLT_CUT_S".to_owned(),
        bolt_cut_faces: vec![ElementFace { elem_index: 0, face_id: 1 }],
        bolt_axis: [0.0, 0.0, 1.0],
        preload_n: 8500.0,
        contacts: vec![ContactPairSpec {
            interaction_name: "STEEL_AL".to_owned(),
            slave_name: "FLANGE_SLAVE_S".to_owned(),
            slave_faces: vec![ElementFace { elem_index: 1, face_id: 2 }],
            master_name: "HEAD_MASTER_S".to_owned(),
            master_faces: vec![ElementFace { elem_index: 2, face_id: 3 }],
            normal_stiffness_pa_m: 1.0e11,
            friction_coeff: 0.15,
            stick_slope_pa_m: 5.0e3,
        }],
        step2_loads: vec![],
        nlgeom: true,
    };
    let c_inp = emit_bolt_contact_inp(&bc_spec);
    assert!(c_inp.is_ok());
    let Ok(c_inp) = c_inp else { return };
    assert!(c_inp.contains("*SURFACE INTERACTION, NAME=STEEL_AL"));
    assert!(c_inp.contains("*FRICTION\n1.500000000000e-1, 5.000000000000e3"));
    assert!(c_inp.contains("*CONTACT PAIR, INTERACTION=STEEL_AL, TYPE=SURFACE TO SURFACE"));
    assert!(c_inp.contains("*CONTACT FILE\nCDIS, CSTR"));

    let dat = " total heat generation for set HOT_END_N and time  0.1000000E+01\n\n  2.350200E+02\n";
    let rfl = parse_calculix_dat_rfl_totals(dat);
    assert!(rfl.is_ok());
    let Ok(rfl) = rfl else { return };
    assert_eq!(rfl.len(), 1);
    assert!((rfl.first().map_or(0.0, |v| v.1) - 235.02).abs() < 1e-6);
    assert!(certify_coupled_thermal(235.02, 235.020001).is_ok());

    let frd = " -4  NDTEMP      1    1\n -1         1  9.73150E+02\n -1         2  6.50000E+02\n -3\n";
    let ndt = parse_calculix_frd_ndtemp(frd);
    assert!(ndt.is_ok());
    let Ok(ndt) = ndt else { return };
    assert!((ndt.get(&0).copied().unwrap_or(0.0) - 973.15).abs() < 1e-6);

    let mut tmap = BTreeMap::new();
    for ni in 0..mesh10.nodes.len() {
        let _p = tmap.insert(ni, 423.15);
    }
    let q_out = integrate_film_heat_outflow_w(&mesh10, &th_spec.film_bcs, &tmap);
    assert!(q_out.is_ok());
    let Ok(q_out) = q_out else { return };
    assert!(q_out > 0.0);

    let (a, b) = (0.02, 0.03);
    let cyl_spec = ThermalCylinderSpec {
        r_inner_m: a,
        r_outer_m: b,
        t_inner_k: 973.15,
        t_outer_k: 323.15,
        e_pa: 193e9,
        nu: 0.29,
        alpha_per_k: 1.73e-5,
    };
    let p_in = timoshenko_goodier_thermal_cylinder(cyl_spec, a);
    let p_out = timoshenko_goodier_thermal_cylinder(cyl_spec, b);
    assert!(p_in.is_ok() && p_out.is_ok());
    let (Ok(pi), Ok(po)) = (p_in, p_out) else { return };
    assert!(pi.sigma_r_pa.abs() < 1e-6);
    assert!(po.sigma_r_pa.abs() < 1e-6);
    assert!(pi.sigma_theta_pa < 0.0);
    assert!(po.sigma_theta_pa > 0.0);
    assert!((pi.sigma_z_pa - (pi.sigma_r_pa + pi.sigma_theta_pa)).abs() < 1e-9);

    let n_int = 2000_u32;
    let dr = (b - a) / f64::from(n_int);
    let mut axial_int = 0.0_f64;
    for i in 0..n_int {
        let rm = a + (f64::from(i) + 0.5) * dr;
        if let Ok(pt) = timoshenko_goodier_thermal_cylinder(cyl_spec, rm) {
            axial_int += rm * pt.sigma_z_pa * dr;
        }
    }
    assert!(axial_int.abs() / (b * b * po.sigma_theta_pa.abs()) < 1e-4);

    let t_tip = annular_fin_tip_temp_k(0.02, 0.04, 0.002, 16.0, 35.0, 973.15, 323.15);
    assert!(t_tip.is_ok());
    let Ok(tt) = t_tip else { return };
    assert!(tt > 323.15 && tt < 973.15);
}

#[test]
fn vdi2230_radial6_m6_and_steam1830_m3_cases() {
    let radial6_m6 = BoltJointSpec {
        name: "radial6_M6_Al6061".to_owned(),
        bolt_d_mm: 6.0,
        pitch_mm: 1.0,
        dw_mm: 9.2,
        dh_mm: 6.6,
        da_mm: 24.0,
        lk_mm: 14.0,
        l_shank_mm: 8.0,
        l_thread_free_mm: 6.0,
        m_eng_mm: 12.0,
        e_bolt_mpa: 205_000.0,
        e_plate_mpa: 68_900.0,
        alpha_bolt_per_k: 11.5e-6,
        alpha_plate_per_k: 23.6e-6,
        delta_t_k: 40.0,
        f_a_max_n: 74.0,
        f_a_min_n: 0.0,
        f_q_n: 0.0,
        mu_interface: 0.15,
        mu_bearing: 0.14,
        mu_thread: 0.14,
        alpha_a: 1.6,
        rp02_bolt_mpa: 640.0,
        rm_bolt_mpa: 800.0,
        rm_plate_mpa: 310.0,
        p_max_allow_plate_mpa: 250.0,
        load_intro_n: 0.7,
        engagement: EngagementKind::TappedHole,
        roughness: SurfaceRoughness::Medium,
        n_interfaces: 1,
    };
    let r6 = evaluate_vdi2230_joint(&radial6_m6);
    assert!(r6.is_ok());
    let Ok(r6) = r6 else { return };
    assert!(r6.preload_shift_thermal_n > 0.0);
    assert!(r6.passed_fatigue);
    assert!(r6.passed_preload);
    assert!(r6.strip_ratio_rs < 1.0);
    assert!((r6.a_s_mm2 - 20.1).abs() < 0.3);

    let mut steel_in_steel = radial6_m6.clone();
    steel_in_steel.rm_plate_mpa = 800.0;
    let rs_ok = evaluate_vdi2230_joint(&steel_in_steel);
    assert!(rs_ok.is_ok());
    let Ok(rs_ok) = rs_ok else { return };
    assert!(rs_ok.strip_ratio_rs > 1.0 && rs_ok.passed_stripping);

    let steam_m3 = BoltJointSpec {
        name: "steam1830_M3_short_grip".to_owned(),
        bolt_d_mm: 3.0,
        pitch_mm: 0.5,
        dw_mm: 5.0,
        dh_mm: 3.4,
        da_mm: 10.0,
        lk_mm: 6.0,
        l_shank_mm: 0.0,
        l_thread_free_mm: 6.0,
        m_eng_mm: 6.0,
        e_bolt_mpa: 205_000.0,
        e_plate_mpa: 110_000.0,
        alpha_bolt_per_k: 11.5e-6,
        alpha_plate_per_k: 10.5e-6,
        delta_t_k: 100.0,
        f_a_max_n: 120.0,
        f_a_min_n: 0.0,
        f_q_n: 0.0,
        mu_interface: 0.15,
        mu_bearing: 0.14,
        mu_thread: 0.14,
        alpha_a: 1.6,
        rp02_bolt_mpa: 640.0,
        rm_bolt_mpa: 800.0,
        rm_plate_mpa: 200.0,
        p_max_allow_plate_mpa: 280.0,
        load_intro_n: 0.8,
        engagement: EngagementKind::TappedHole,
        roughness: SurfaceRoughness::Medium,
        n_interfaces: 1,
    };
    let s3 = evaluate_vdi2230_joint(&steam_m3);
    assert!(s3.is_ok());
    let Ok(s3) = s3 else { return };
    assert!((s3.a_s_mm2 - 5.03).abs() < 0.1);
    assert!((s3.f_z_um - 8.0).abs() < 1e-9);
    assert!(s3.preload_loss_embed_n / s3.f_m_min_n > 0.3);
    assert!((embedding_loss_um(SurfaceRoughness::Coarse, 2) - 13.0).abs() < 1e-9);
}

#[test]
fn din743_fkm_and_iso281_continuity() {
    let sh = evaluate_din743_shaft(&Din743NotchSpec {
        d_mm: 20.0,
        outer_d_mm: 30.0,
        fillet_r_mm: 2.0,
        rm_mpa: 700.0,
        sigma_wb_mpa: 320.0,
        tau_wt_mpa: 190.0,
        rz_um: 6.3,
        k_v: 1.0,
        sigma_a_mpa: 65.0,
        tau_a_mpa: 35.0,
        is_keyway: false,
    });
    assert!(sh.is_ok());
    let Ok(sh) = sh else { return };
    assert!(sh.alpha_k > 1.2 && sh.beta_sigma >= 1.0 && sh.beta_sigma <= sh.alpha_k);
    assert!(sh.k2_size > 0.8 && sh.k2_size <= 1.0);
    assert!(sh.passed);

    let m_steel = fkm_mean_stress_sensitivity(FkmMaterialKind::Steel, 600.0);
    assert!((m_steel - 0.11).abs() < 1e-9);
    assert!((fkm_mean_stress_sensitivity(FkmMaterialKind::GreyIron, 250.0) - 0.5).abs() < 1e-9);
    let k_ak = fkm_haigh_factor(m_steel, 100.0, 100.0);
    assert!(k_ak.is_ok());
    let Ok(k_ak) = k_ak else { return };
    assert!((k_ak - 1.0 / 1.11).abs() < 1e-9);
    let util = fkm_static_utilization(150.0, 300.0, 1.15, 1.3);
    assert!(util.is_ok());
    let Ok(util) = util else { return };
    assert!(util < 1.0);

    let nu_40 = mineral_oil_iso_vg46_cst(40.0);
    let nu_100 = mineral_oil_iso_vg46_cst(100.0);
    assert!(nu_40.is_ok() && nu_100.is_ok());
    let (Ok(nu_40), Ok(nu_100)) = (nu_40, nu_100) else { return };
    assert!((nu_40 - 46.0).abs() < 0.2);
    assert!((nu_100 - 6.8).abs() < 0.1);

    for name in ["618/5", "61900", "6001"] {
        let b = skf_catalog_bearing(name);
        assert!(b.is_some());
        let Some(b) = b else { continue };
        let r_lo = evaluate_iso281_life(&b, 0.1 * b.dyn_c_n, 1500.0, 0.5, 46.0);
        assert!(r_lo.is_ok());
        let Ok(r_lo) = r_lo else { continue };
        assert!(r_lo.a_iso >= 0.1 && r_lo.a_iso <= 50.0);
        assert!(r_lo.l10mh > 0.0);
    }

    let Some(b61900) = skf_catalog_bearing("61900") else { return };
    let nu1 = 45.0 * 1500.0_f64.powf(-0.5) * 16.0_f64.powf(-0.5);
    let a04_l = evaluate_iso281_life(&b61900, 300.0, 1500.0, 0.5, 0.3999 * nu1);
    let a04_r = evaluate_iso281_life(&b61900, 300.0, 1500.0, 0.5, 0.4001 * nu1);
    let a10_l = evaluate_iso281_life(&b61900, 300.0, 1500.0, 0.5, 0.9999 * nu1);
    let a10_r = evaluate_iso281_life(&b61900, 300.0, 1500.0, 0.5, 1.0001 * nu1);
    assert!(a04_l.is_ok() && a04_r.is_ok() && a10_l.is_ok() && a10_r.is_ok());
    let (Ok(a04_l), Ok(a04_r), Ok(a10_l), Ok(a10_r)) = (a04_l, a04_r, a10_l, a10_r) else {
        return;
    };
    assert!((a04_l.a_iso - a04_r.a_iso).abs() / a04_l.a_iso < 5e-3);
    assert!((a10_l.a_iso - a10_r.a_iso).abs() / a10_l.a_iso < 5e-3);
}
