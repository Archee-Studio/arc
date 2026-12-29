use std::collections::BTreeMap;

use arc_kernel::geom::{BrepArena, Transform3, Vec3};
use arc_kernel::mesh::{TessOptions, tessellate_solid};
use arc_sim::fea::{
    CaeElement, CaeFormat, CaeMesh, CaeNode, ElementKind, MaterialSpec, digest_bytes,
    format_nastran_float_8, lift_gmsh_msh41, lift_nastran_bdf, parse_nastran_float, probe_bytes,
    read_mesh_from_fs, validate_mesh_quality, write_mesh_to_fs,
};
use arc_sys::fs::MemFs;

fn approx_rel(a: f64, b: f64, tol: f64) -> bool {
    let scale = b.abs().max(1.0);
    (a - b).abs() <= tol * scale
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
    CaeMesh {
        nodes,
        elements,
        material_groups,
        bc_sets: BTreeMap::new(),
        node_scalars: BTreeMap::new(),
    }
}

#[test]
fn parses_nastran_compact_floats_and_fixed_8_col_cards() {
    let cases = [
        ("2.1+5", 210000.0),
        ("1.2-4", 0.00012),
        (" -1.5-3 ", -0.0015),
        (".5-2", 0.005),
        ("3.0D+02", 300.0),
        ("2.1E+11", 2.1e11),
        ("0.0-9", 0.0),
    ];
    for (raw, expected) in cases {
        let parsed = parse_nastran_float(raw);
        assert!(parsed.is_ok());
        if let Ok(v) = parsed {
            assert!(approx_rel(v, expected, 1e-12));
        }
    }
    assert!(parse_nastran_float("1.0+400").is_err());
    assert!(parse_nastran_float("1.2.3").is_err());
    assert!(parse_nastran_float("   ").is_err());
    let f8 = format_nastran_float_8(0.00012);
    assert!(f8.is_ok());
    if let Ok(s) = f8 {
        assert_eq!(s.len(), 8);
    }

    let fixed_bdf = concat!(
        "SOL 101\n",
        "BEGIN BULK\n",
        "$ launch truss snippet\n",
        "GRID           1       0     0.0     0.0     0.0\n",
        "GRID           2       0   2.1+5   1.2-4     0.0\n",
        "GRID           3       0     0.0   2.1+5     0.0\n",
        "CTRIA3         1       1       1       2       3\n",
        "MAT1           1   2.1+5          3.0-1  7.85+3 \n",
        "SPC1          10  123456       1       2\n",
        "FORCE         20       3       0   1.5+3     0.0     1.0     0.0\n",
        "ENDDATA\n",
    );
    let lifted = lift_nastran_bdf(fixed_bdf);
    assert!(lifted.is_ok());
    if let Ok((mesh, report)) = lifted {
        assert_eq!(report.lifted_nodes, 3);
        assert_eq!(report.lifted_elements, 1);
        assert_eq!(report.skipped_sections, vec!["SOL 101".to_owned()]);
        if let Some(n2) = mesh.nodes.get(1) {
            assert!(approx_rel(n2.pos.x, 210000.0, 1e-12));
            assert!(approx_rel(n2.pos.y, 0.00012, 1e-12));
        }
        if let Some(mat) = mesh.material_groups.get(&1) {
            assert!(approx_rel(mat.youngs_modulus, 210000.0, 1e-12));
            assert!(approx_rel(mat.poissons_ratio, 0.3, 1e-12));
            assert!(approx_rel(mat.density, 7850.0, 1e-12));
        }
    }
}

#[test]
fn converts_kernel_trimesh_and_writes_via_memfs_probe() {
    let mut arena = BrepArena::new();
    let solid = arena.make_box("turbopump_flange", Vec3::new(0.24, 0.24, 0.08), Transform3::IDENTITY);
    assert!(solid.is_ok());
    if let Ok(sid) = solid {
        let tri = tessellate_solid(&arena, sid, TessOptions::default());
        assert!(tri.is_ok());
        if let Ok(tri_mesh) = tri {
            let cae = CaeMesh::from_tri_mesh(&tri_mesh, 1);
            assert!(cae.is_ok());
            if let Ok(mut mesh) = cae {
                let mut stress = Vec::with_capacity(mesh.nodes.len());
                for (i, _n) in mesh.nodes.iter().enumerate() {
                    stress.push(1.2e8 + f64::from(u32::try_from(i).unwrap_or(0)) * 5.0e5);
                }
                let _prev = mesh.node_scalars.insert("von_mises_pa".to_owned(), stress);
                assert!(validate_mesh_quality(&mesh).is_ok());

                let mut fs = MemFs::new();
                for fmt in [
                    CaeFormat::GmshMsh41,
                    CaeFormat::NastranBdf,
                    CaeFormat::AnsysCdb,
                    CaeFormat::VtkLegacy,
                ] {
                    let path = format!("out/flange.{}", fmt.extension());
                    let d1 = write_mesh_to_fs(&mut fs, &path, &mesh, fmt, "turbopump_flange");
                    let d2 = write_mesh_to_fs(&mut fs, &path, &mesh, fmt, "turbopump_flange");
                    assert!(d1.is_ok());
                    assert_eq!(d1.as_ref().ok(), d2.as_ref().ok());
                    let loaded = read_mesh_from_fs(&fs, &path);
                    assert!(loaded.is_ok());
                    if let (Ok(hex), Ok((probe, lm))) = (d1, loaded) {
                        assert_eq!(probe.format, fmt);
                        assert_eq!(probe.digest_hex, hex);
                        assert_eq!(lm.nodes.len(), mesh.nodes.len());
                        assert_eq!(lm.elements.len(), mesh.elements.len());
                    }
                }
            }
        }
    }
    let bad = probe_bytes(b"not a cae payload");
    assert!(bad.is_err());
    assert_eq!(digest_bytes(b"arc").len(), 64);
}

#[test]
fn rejects_degenerate_elements_orphans_and_malformed_gmsh() {
    let zero_bar = CaeMesh {
        nodes: vec![
            CaeNode { id: 1, pos: Vec3::new(0.0, 0.0, 0.0) },
            CaeNode { id: 2, pos: Vec3::new(0.0, 0.0, 0.0) },
        ],
        elements: vec![CaeElement {
            id: 1,
            kind: ElementKind::Bar2,
            material_id: 1,
            nodes: vec![1, 2],
        }],
        ..CaeMesh::default()
    };
    assert!(validate_mesh_quality(&zero_bar).is_err());

    let inverted_tet = CaeMesh {
        nodes: vec![
            CaeNode { id: 1, pos: Vec3::new(0.0, 0.0, 0.0) },
            CaeNode { id: 2, pos: Vec3::new(0.0, 1.0, 0.0) },
            CaeNode { id: 3, pos: Vec3::new(1.0, 0.0, 0.0) },
            CaeNode { id: 4, pos: Vec3::new(0.0, 0.0, 1.0) },
        ],
        elements: vec![CaeElement {
            id: 1,
            kind: ElementKind::Tet4,
            material_id: 1,
            nodes: vec![1, 2, 3, 4],
        }],
        ..CaeMesh::default()
    };
    assert!(validate_mesh_quality(&inverted_tet).is_err());

    let mut orphan = turbopump_rotor_hub_mesh();
    orphan.nodes.push(CaeNode { id: 99, pos: Vec3::new(1.0, 1.0, 1.0) });
    assert!(validate_mesh_quality(&orphan).is_err());

    let gmsh_with_skipped = concat!(
        "$MeshFormat\n4.1 0 8\n$EndMeshFormat\n",
        "$PhysicalNames\n1\n3 1 \"hub\"\n$EndPhysicalNames\n",
        "$Nodes\n1 3 1 3\n3 1 0 3\n1\n2\n3\n0 0 0\n1 0 0\n0 1 0\n$EndNodes\n",
        "$Elements\n1 1 1 1\n2 1 2 1\n1 1 2 3\n$EndElements\n",
    );
    let lifted = lift_gmsh_msh41(gmsh_with_skipped);
    assert!(lifted.is_ok());
    if let Ok((_m, rep)) = lifted {
        assert_eq!(rep.lifted_nodes, 3);
        assert_eq!(rep.lifted_elements, 1);
        assert_eq!(rep.skipped_sections, vec!["$PhysicalNames".to_owned()]);
    }

    let unclosed = "$MeshFormat\n4.1 0 8\n$EndMeshFormat\n$CustomBlock\nfoo\n";
    assert!(lift_gmsh_msh41(unclosed).is_err());
    let dup_nodes = concat!(
        "$MeshFormat\n4.1 0 8\n$EndMeshFormat\n",
        "$Nodes\n0 0 0 0\n$EndNodes\n",
        "$Nodes\n0 0 0 0\n$EndNodes\n",
        "$Elements\n0 0 0 0\n$EndElements\n",
    );
    assert!(lift_gmsh_msh41(dup_nodes).is_err());
}
