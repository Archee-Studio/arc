use arc_mesh::Skin;
use arc_solid::V3;

use super::{
    TwinError, TwinPart, ifc_guid, ifc4_spf, usda_scene, verify_ifc4_spf, verify_usda_scene,
};

fn tetra_part(name: &str, material: &str, mass_kg: f64) -> TwinPart {
    let skin = Skin {
        points: vec![
            V3::new(0.0, 0.0, 0.0),
            V3::new(100.0, 0.0, 0.0),
            V3::new(0.0, 100.0, 0.0),
            V3::new(0.0, 0.0, 100.0),
        ],
        faces: vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]],
        on: Vec::new(),
        surfaces: Vec::new(),
    };
    TwinPart {
        name: name.to_owned(),
        material: material.to_owned(),
        mass_kg,
        skin,
    }
}

fn sample_parts() -> Vec<TwinPart> {
    vec![
        tetra_part("Base Bracket", "6061 Aluminum", 1.25),
        tetra_part("Drive Shaft", "4140 Steel", 3.4),
        tetra_part("Busbar", "Copper C110", 0.6),
    ]
}

#[test]
fn ifc_guid_is_deterministic_22_char_spec_alphabet() {
    let a = ifc_guid("project:pump");
    let b = ifc_guid("project:pump");
    let c = ifc_guid("project:valve");
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_eq!(a.len(), 22);
    assert!(matches!(a.as_bytes().first(), Some(b'0'..=b'3')));
    let alphabet = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
    assert!(a.chars().all(|ch| alphabet.contains(ch)));
}

#[test]
fn ifc4_spf_emits_valid_hierarchy_mesh_pset_and_qto() {
    let parts = sample_parts();
    let spf = ifc4_spf("Pump Skid", &parts);
    assert_eq!(verify_ifc4_spf(&spf), Ok(()));
    assert!(spf.starts_with("ISO-10303-21;"));
    assert!(spf.contains("FILE_SCHEMA(('IFC4'));"));
    assert!(spf.contains("IFCPROJECT("));
    assert!(spf.contains("IFCSITE("));
    assert!(spf.contains("IFCBUILDING("));
    assert!(spf.contains("IFCBUILDINGSTOREY("));
    assert!(spf.contains("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)"));
    assert!(spf.contains("IFCSIUNIT(*,.MASSUNIT.,.KILO.,.GRAM.)"));
    assert!(spf.contains("IFCTRIANGULATEDFACESET("));
    assert!(spf.contains("Pset_ArcPart"));
    assert!(spf.contains("Qto_ArcPartBaseQuantities"));
    assert!(spf.contains("IFCRELCONTAINEDINSPATIALSTRUCTURE("));
    assert_eq!(spf.matches("IFCBUILDINGELEMENTPROXY(").count(), 3);
    assert_eq!(spf.matches("IFCRELASSOCIATESMATERIAL(").count(), 3);
    assert!(spf.trim_end().ends_with("END-ISO-10303-21;"));
}

#[test]
fn ifc4_spf_escapes_quotes_and_unicode() {
    let part = tetra_part("Cap's #1 Ø12", "Alu's Alloy", 0.5);
    let spf = ifc4_spf("Line'A", &[part]);
    assert_eq!(verify_ifc4_spf(&spf), Ok(()));
    assert!(spf.contains("Cap''s #1 \\X2\\00D8\\X0\\12"));
    assert!(spf.contains("Alu''s Alloy"));
}

#[test]
fn ifc4_spf_handles_empty_parts_and_degenerate_faces() {
    let empty_spf = ifc4_spf("EmptyProj", &[]);
    assert_eq!(verify_ifc4_spf(&empty_spf), Ok(()));
    assert!(!empty_spf.contains("IFCRELCONTAINEDINSPATIALSTRUCTURE("));

    let bad_mesh = TwinPart {
        name: "Sliver".to_owned(),
        material: "Steel".to_owned(),
        mass_kg: f64::NAN,
        skin: Skin {
            points: vec![V3::new(0.0, 0.0, 0.0), V3::new(1.0, 0.0, 0.0)],
            faces: vec![[0, 0, 1], [0, 1, 9]],
            on: Vec::new(),
            surfaces: Vec::new(),
        },
    };
    let spf = ifc4_spf("SliverProj", &[bad_mesh]);
    assert_eq!(verify_ifc4_spf(&spf), Ok(()));
    assert!(!spf.contains("IFCTRIANGULATEDFACESET("));
    assert!(spf.contains("IFCMASSMEASURE(0.)"));
}

#[test]
fn ifc4_verifier_rejects_corrupt_inputs() {
    let valid = ifc4_spf("Check", &[tetra_part("Block", "Steel", 1.0)]);
    assert_eq!(
        verify_ifc4_spf("bad"),
        Err(TwinError::MissingHeader("ISO-10303-21;"))
    );
    assert_eq!(
        verify_ifc4_spf(&valid.replace("FILE_SCHEMA(('IFC4'));", "FILE_SCHEMA(('IFC2X3'));")),
        Err(TwinError::MissingHeader("FILE_SCHEMA(('IFC4'));"))
    );
    assert_eq!(
        verify_ifc4_spf(&valid.replace("END-ISO-10303-21;", "")),
        Err(TwinError::MissingFooter("END-ISO-10303-21;"))
    );
    assert_eq!(
        verify_ifc4_spf(
            &valid
                .replace("IFCTRIANGULATEDFACESET(", "IFCFACETEDBREP(")
                .replace("IFCPROJECT(", "IFCBOGUS(")
        ),
        Err(TwinError::MissingEntity("IFCPROJECT"))
    );
    let bad_ref = valid.replace(
        "IFCUNITASSIGNMENT((#6,#7,#8,#9,#10))",
        "IFCUNITASSIGNMENT((#6,#7,#8,#9,#9999))",
    );
    assert_eq!(
        verify_ifc4_spf(&bad_ref),
        Err(TwinError::InvalidEntityRef("#9999".to_owned()))
    );
    let bad_idx = valid.replace("(1,3,2)", "(0,3,2)");
    assert_eq!(
        verify_ifc4_spf(&bad_idx),
        Err(TwinError::InvalidFaceIndex("0 not in 1..=4".to_owned()))
    );
    let bad_guid = valid.replace(&ifc_guid("project:Check"), "9999999999999999999999");
    assert_eq!(
        verify_ifc4_spf(&bad_guid),
        Err(TwinError::InvalidGuid("9999999999999999999999".to_owned()))
    );
}

#[test]
fn usda_scene_emits_valid_physics_mesh_and_pbr_materials() {
    let parts = sample_parts();
    let usda = usda_scene("Pump Skid", &parts);
    assert_eq!(verify_usda_scene(&usda), Ok(()));
    assert!(usda.starts_with("#usda 1.0"));
    assert!(usda.contains("defaultPrim = \"Pump_Skid\""));
    assert!(usda.contains("metersPerUnit = 1"));
    assert!(usda.contains("upAxis = \"Z\""));
    assert!(usda.contains("def PhysicsScene \"PhysicsScene\""));
    assert!(usda.contains("float physics:gravityMagnitude = 9.81"));
    assert!(usda.contains("prepend apiSchemas = [\"PhysicsRigidBodyAPI\", \"PhysicsMassAPI\"]"));
    assert!(
        usda.contains("prepend apiSchemas = [\"MaterialBindingAPI\", \"PhysicsCollisionAPI\"]")
    );
    assert!(usda.contains("float physics:mass = 1.25"));
    assert!(usda.contains("uniform token info:id = \"UsdPreviewSurface\""));
    assert!(usda.contains("(0.1, 0, 0)"));
    assert!(usda.contains("float3[] extent = [(0, 0, 0), (0.1, 0.1, 0.1)]"));
    assert_eq!(usda.matches("def Mesh \"Geometry\"").count(), 3);
    assert_eq!(usda.matches("def Material ").count(), 3);
}

#[test]
fn usda_scene_deduplicates_material_and_sibling_prim_names() {
    let parts = vec![
        tetra_part("123-Bolts", "Steel", 0.2),
        tetra_part("123-Bolts", "Steel", 0.2),
    ];
    let usda = usda_scene("99Root", &parts);
    assert_eq!(verify_usda_scene(&usda), Ok(()));
    assert!(usda.contains("defaultPrim = \"_99Root\""));
    assert!(usda.contains("def Xform \"_123_Bolts\""));
    assert!(usda.contains("def Xform \"_123_Bolts_1\""));
    assert_eq!(usda.matches("def Material ").count(), 1);
}

#[test]
fn usda_verifier_rejects_corrupt_inputs() {
    let valid = usda_scene("Rig", &[tetra_part("Link", "Aluminum", 2.0)]);
    assert_eq!(
        verify_usda_scene("not usd"),
        Err(TwinError::InvalidUsdHeader)
    );
    assert_eq!(
        verify_usda_scene(&valid.replace("upAxis = \"Z\"", "")),
        Err(TwinError::MissingUsdField("upAxis ="))
    );
    assert_eq!(
        verify_usda_scene(&valid.replace(
            "faceVertexCounts = [3, 3, 3, 3]",
            "faceVertexCounts = [3, 3]"
        )),
        Err(TwinError::UsdMeshMismatch(
            "faceVertexIndices len 12 != sum(faceVertexCounts) 6".to_owned()
        ))
    );
    assert_eq!(
        verify_usda_scene(&valid.replace(
            "faceVertexIndices = [0, 2, 1,",
            "faceVertexIndices = [99, 2, 1,"
        )),
        Err(TwinError::UsdMeshMismatch("index 99 >= 4".to_owned()))
    );
}
