use std::collections::BTreeMap;

use arc_kernel::geom::{Aabb3, Vec3};
use arc_sys::format::detect;
use arc_sim::fea::{
    BcEntry, BcKind, CaeElement, CaeMesh, CaeNode, ElementKind, MaterialSpec,
    FORMATS, emit_ansys_cdb, emit_gmsh_msh41, emit_nastran_bdf, emit_vtk_legacy, emit_vtk_vtu,
    lift_ansys_cdb, lift_gmsh_msh41, lift_nastran_bdf, lift_vtk_legacy, validate_mesh_quality,
};

fn approx_rel(a: f64, b: f64, tol: f64) -> bool {
    let scale = b.abs().max(1.0);
    (a - b).abs() <= tol * scale
}

fn assert_aabb_eq(a: Aabb3, b: Aabb3, tol: f64) {
    assert!(approx_rel(a.min.x, b.min.x, tol));
    assert!(approx_rel(a.min.y, b.min.y, tol));
    assert!(approx_rel(a.min.z, b.min.z, tol));
    assert!(approx_rel(a.max.x, b.max.x, tol));
    assert!(approx_rel(a.max.y, b.max.y, tol));
    assert!(approx_rel(a.max.z, b.max.z, tol));
}

fn assert_scalars_eq(a: &BTreeMap<String, Vec<f64>>, b: &BTreeMap<String, Vec<f64>>, tol: f64) {
    assert_eq!(a.len(), b.len());
    for (key, av) in a {
        let bv_opt = b.get(key);
        assert!(bv_opt.is_some());
        if let Some(bv) = bv_opt {
            assert_eq!(av.len(), bv.len());
            for (x, y) in av.iter().zip(bv.iter()) {
                assert!(approx_rel(*x, *y, tol));
            }
        }
    }
}

fn launch_tower_truss_mesh() -> CaeMesh {
    let nodes = vec![
        CaeNode { id: 1, pos: Vec3::new(0.0, 0.0, 0.0) },
        CaeNode { id: 2, pos: Vec3::new(4.0, 0.0, 0.0) },
        CaeNode { id: 3, pos: Vec3::new(4.0, 4.0, 0.0) },
        CaeNode { id: 4, pos: Vec3::new(0.0, 4.0, 0.0) },
        CaeNode { id: 5, pos: Vec3::new(0.0, 0.0, 12.0) },
        CaeNode { id: 6, pos: Vec3::new(4.0, 0.0, 12.0) },
        CaeNode { id: 7, pos: Vec3::new(4.0, 4.0, 12.0) },
        CaeNode { id: 8, pos: Vec3::new(0.0, 4.0, 12.0) },
    ];
    let elements = vec![
        CaeElement { id: 1, kind: ElementKind::Bar2, material_id: 1, nodes: vec![1, 5] },
        CaeElement { id: 2, kind: ElementKind::Bar2, material_id: 1, nodes: vec![2, 6] },
        CaeElement { id: 3, kind: ElementKind::Bar2, material_id: 1, nodes: vec![3, 7] },
        CaeElement { id: 4, kind: ElementKind::Bar2, material_id: 1, nodes: vec![4, 8] },
        CaeElement { id: 5, kind: ElementKind::Bar2, material_id: 1, nodes: vec![1, 6] },
        CaeElement { id: 6, kind: ElementKind::Bar2, material_id: 1, nodes: vec![2, 7] },
        CaeElement { id: 7, kind: ElementKind::Quad4, material_id: 1, nodes: vec![5, 6, 7, 8] },
        CaeElement { id: 8, kind: ElementKind::Tri3, material_id: 1, nodes: vec![1, 2, 6] },
    ];
    let mut material_groups = BTreeMap::new();
    let _prev = material_groups.insert(
        1,
        MaterialSpec {
            id: 1,
            youngs_modulus: 2.1e11,
            poissons_ratio: 0.3,
            density: 7850.0,
        },
    );
    let mut bc_sets = BTreeMap::new();
    let _prev_bc = bc_sets.insert(
        10,
        vec![BcEntry {
            set_id: 10,
            kind: BcKind::Spc1,
            components: 123456,
            node_ids: vec![1, 2, 3, 4],
            magnitude: 0.0,
            direction: Vec3::ZERO,
        }],
    );
    let _prev_load = bc_sets.insert(
        20,
        vec![BcEntry {
            set_id: 20,
            kind: BcKind::Force,
            components: 0,
            node_ids: vec![6],
            magnitude: 8.5e4,
            direction: Vec3::new(1.0, 0.0, 0.0),
        }],
    );
    let mut node_scalars = BTreeMap::new();
    let _prev_s = node_scalars.insert(
        "von_mises_pa".to_owned(),
        vec![1.45e8, 1.82e8, 1.21e8, 1.18e8, 9.4e7, 2.35e8, 8.8e7, 8.1e7],
    );
    let _prev_t = node_scalars.insert(
        "temp_k".to_owned(),
        vec![298.0, 301.5, 297.2, 296.8, 294.1, 295.0, 293.5, 293.2],
    );
    CaeMesh { nodes, elements, material_groups, bc_sets, node_scalars }
}

fn turbopump_rotor_hub_mesh() -> CaeMesh {
    let nodes = vec![
        CaeNode { id: 1, pos: Vec3::new(0.0, 0.0, 0.0) },
        CaeNode { id: 2, pos: Vec3::new(0.09, 0.0, 0.0) },
        CaeNode { id: 3, pos: Vec3::new(0.09, 0.09, 0.0) },
        CaeNode { id: 4, pos: Vec3::new(0.0, 0.09, 0.0) },
        CaeNode { id: 5, pos: Vec3::new(0.0, 0.0, 0.085) },
        CaeNode { id: 6, pos: Vec3::new(0.09, 0.0, 0.085) },
        CaeNode { id: 7, pos: Vec3::new(0.09, 0.09, 0.085) },
        CaeNode { id: 8, pos: Vec3::new(0.0, 0.09, 0.085) },
        CaeNode { id: 9, pos: Vec3::new(0.045, 0.045, 0.145) },
    ];
    let elements = vec![
        CaeElement {
            id: 1,
            kind: ElementKind::Hex8,
            material_id: 2,
            nodes: vec![1, 2, 3, 4, 5, 6, 7, 8],
        },
        CaeElement {
            id: 2,
            kind: ElementKind::Tet4,
            material_id: 2,
            nodes: vec![5, 6, 7, 9],
        },
        CaeElement {
            id: 3,
            kind: ElementKind::Tet4,
            material_id: 2,
            nodes: vec![5, 7, 8, 9],
        },
    ];
    let mut material_groups = BTreeMap::new();
    let _prev = material_groups.insert(
        2,
        MaterialSpec {
            id: 2,
            youngs_modulus: 1.138e11,
            poissons_ratio: 0.342,
            density: 4430.0,
        },
    );
    let mut node_scalars = BTreeMap::new();
    let _prev_s = node_scalars.insert(
        "von_mises_pa".to_owned(),
        vec![4.1e8, 4.3e8, 4.25e8, 4.15e8, 3.8e8, 3.95e8, 3.9e8, 3.75e8, 2.6e8],
    );
    CaeMesh { nodes, elements, material_groups, bc_sets: BTreeMap::new(), node_scalars }
}

#[test]
fn roundtrip_launch_tower_and_rotor_hub_across_all_codecs() {
    let tower = launch_tower_truss_mesh();
    assert!(validate_mesh_quality(&tower).is_ok());
    assert!(tower.aabb().is_ok());

    let hub = turbopump_rotor_hub_mesh();
    let hub_q = validate_mesh_quality(&hub);
    assert!(hub_q.is_ok());
    if let Ok(q) = hub_q {
        assert!(q.total_volume > 0.0);
        assert_eq!(q.orphan_nodes, 0);
    }

    for mesh in [&tower, &hub] {
        let orig_aabb = mesh.aabb();
        assert!(orig_aabb.is_ok());

        let msh_a = emit_gmsh_msh41(mesh);
        let msh_b = emit_gmsh_msh41(mesh);
        assert!(msh_a.is_ok());
        assert_eq!(msh_a.as_ref().ok(), msh_b.as_ref().ok());
        if let (Ok(msh_text), Ok(&aabb0)) = (msh_a, orig_aabb.as_ref()) {
            assert_eq!(detect(&FORMATS, "", msh_text.as_bytes()).map(|row| row.name), Some("msh"));
            let lifted = lift_gmsh_msh41(&msh_text);
            assert!(lifted.is_ok());
            if let Ok((lm, rep)) = lifted {
                assert_eq!(rep.lifted_nodes, mesh.nodes.len());
                assert_eq!(rep.lifted_elements, mesh.elements.len());
                assert!(rep.skipped_sections.is_empty());
                if let Ok(la) = lm.aabb() {
                    assert_aabb_eq(aabb0, la, 1e-11);
                }
                assert_scalars_eq(&mesh.node_scalars, &lm.node_scalars, 1e-11);
                assert!(validate_mesh_quality(&lm).is_ok());
            }
        }

        let bdf_a = emit_nastran_bdf(mesh);
        let bdf_b = emit_nastran_bdf(mesh);
        assert!(bdf_a.is_ok());
        assert_eq!(bdf_a.as_ref().ok(), bdf_b.as_ref().ok());
        if let (Ok(bdf_text), Ok(&aabb0)) = (bdf_a, orig_aabb.as_ref()) {
            assert_eq!(detect(&FORMATS, "", bdf_text.as_bytes()).map(|row| row.name), Some("bdf"));
            let lifted = lift_nastran_bdf(&bdf_text);
            assert!(lifted.is_ok());
            if let Ok((lm, rep)) = lifted {
                assert_eq!(rep.lifted_nodes, mesh.nodes.len());
                assert_eq!(rep.lifted_elements, mesh.elements.len());
                assert_eq!(lm.material_groups.len(), mesh.material_groups.len());
                assert_eq!(lm.bc_sets.len(), mesh.bc_sets.len());
                if let Ok(la) = lm.aabb() {
                    assert_aabb_eq(aabb0, la, 1e-11);
                }
                assert!(validate_mesh_quality(&lm).is_ok());
            }
        }

        let cdb_a = emit_ansys_cdb(mesh);
        let cdb_b = emit_ansys_cdb(mesh);
        assert!(cdb_a.is_ok());
        assert_eq!(cdb_a.as_ref().ok(), cdb_b.as_ref().ok());
        if let (Ok(cdb_text), Ok(&aabb0)) = (cdb_a, orig_aabb.as_ref()) {
            assert_eq!(detect(&FORMATS, "", cdb_text.as_bytes()).map(|row| row.name), Some("cdb"));
            let lifted = lift_ansys_cdb(&cdb_text);
            assert!(lifted.is_ok());
            if let Ok((lm, rep)) = lifted {
                assert_eq!(rep.lifted_nodes, mesh.nodes.len());
                assert_eq!(rep.lifted_elements, mesh.elements.len());
                assert_eq!(lm.material_groups.len(), mesh.material_groups.len());
                if let Ok(la) = lm.aabb() {
                    assert_aabb_eq(aabb0, la, 1e-11);
                }
                assert!(validate_mesh_quality(&lm).is_ok());
            }
        }

        let vtk_a = emit_vtk_legacy(mesh, "arc_industrial_hardware");
        let vtk_b = emit_vtk_legacy(mesh, "arc_industrial_hardware");
        assert!(vtk_a.is_ok());
        assert_eq!(vtk_a.as_ref().ok(), vtk_b.as_ref().ok());
        if let (Ok(vtk_text), Ok(&aabb0)) = (vtk_a, orig_aabb.as_ref()) {
            assert_eq!(detect(&FORMATS, "", vtk_text.as_bytes()).map(|row| row.name), Some("vtk"));
            let lifted = lift_vtk_legacy(&vtk_text);
            assert!(lifted.is_ok());
            if let Ok((lm, rep)) = lifted {
                assert_eq!(rep.lifted_nodes, mesh.nodes.len());
                assert_eq!(rep.lifted_elements, mesh.elements.len());
                if let Ok(la) = lm.aabb() {
                    assert_aabb_eq(aabb0, la, 1e-11);
                }
                assert_scalars_eq(&mesh.node_scalars, &lm.node_scalars, 1e-11);
                assert!(validate_mesh_quality(&lm).is_ok());
            }
        }
    }
}

#[test]
fn roundtrip_preserves_multinode_forces_cdb_bcs_gmsh_refs_and_vtu_vectors() {
    let mut mesh = launch_tower_truss_mesh();
    let _ = mesh.bc_sets.insert(
        30,
        vec![BcEntry {
            set_id: 30,
            kind: BcKind::Force,
            components: 0,
            node_ids: vec![6, 7],
            magnitude: 1.0e4,
            direction: Vec3::new(0.0, 1.0, 0.0),
        }],
    );

    let bdf = emit_nastran_bdf(&mesh);
    assert!(bdf.is_ok());
    if let Ok(text) = bdf {
        let force_lines = text.lines().filter(|l| l.starts_with("FORCE,30,")).count();
        assert_eq!(force_lines, 2, "expected one FORCE card per node id");
        assert!(lift_nastran_bdf(&text).is_ok());
    }

    let cdb = emit_ansys_cdb(&mesh);
    assert!(cdb.is_ok());
    if let Ok(text) = cdb {
        assert!(text.contains("D,1,UX,0.0"));
        assert!(text.contains("F,6,FX,"));
        let lifted = lift_ansys_cdb(&text);
        assert!(lifted.is_ok());
        if let Ok((lm, rep)) = lifted {
            assert!(rep.skipped_sections.is_empty(), "skipped={:?}", rep.skipped_sections);
            assert!(lm.bc_sets.contains_key(&1));
            assert!(lm.bc_sets.contains_key(&2));
        }
    }

    let mut bad = launch_tower_truss_mesh();
    bad.elements.push(CaeElement {
        id: 99,
        kind: ElementKind::Bar2,
        material_id: 1,
        nodes: vec![1, 9999],
    });
    assert!(emit_gmsh_msh41(&bad).is_err());

    let mut vectors = BTreeMap::new();
    let disp: Vec<[f64; 3]> = (0..mesh.nodes.len())
        .map(|i| [0.001 * f64::from(u32::try_from(i).unwrap_or(0)), 0.0, -0.002])
        .collect();
    let _ = vectors.insert("displacement_m".to_owned(), disp);
    let vtu = emit_vtk_vtu(&mesh, &vectors);
    assert!(vtu.is_ok());
    if let Ok(xml) = vtu {
        assert!(xml.contains("<VTKFile type=\"UnstructuredGrid\""));
        assert!(xml.contains("Name=\"von_mises_pa\" NumberOfComponents=\"1\""));
        assert!(xml.contains("Name=\"displacement_m\" NumberOfComponents=\"3\""));
        assert!(xml.contains("Name=\"connectivity\""));
        assert!(xml.contains("Name=\"offsets\""));
        assert!(xml.contains("Name=\"types\""));
        assert!(xml.contains("</VTKFile>"));
    }
}
