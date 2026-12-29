use arc_sdk::{ArcSession, EmitView};
use arc_cad::mcad::{GLB_CHUNK_HEADER_SIZE, GLB_CHUNK_JSON, GLB_HEADER_SIZE, validate_glb};
use arc_sys::fs::Fs;

const CRANK_SRC: &str = r#"arcl 0.1.0

pub part SliderCrank() {
    let crank_radius = 45 mm
    let rod_length = 150 mm
    let block_body = extrude(profile: [[0, 0], [120, 0], [120, 180], [0, 180]] mm, height: 90 mm, material: "GX15", finish: "cast")
    let crank_body = revolve(profile: [[0, 0], [45, 0], [45, 24], [0, 24]] mm, axis: [0, 0, 1], angle: 360 deg, material: "C45", finish: "machined")
    join crank on block#main_journal {
        kind = "revolute"
        axis = [0, 0, 1]
        range = [0 deg, 360 deg]
    }
    invariant true, "valid"
}
"#;

#[test]
fn api_emit_glb_contains_pbr_materials_and_clips() {
    let mut session = ArcSession::in_memory();
    let res = session.emit_views("crank", CRANK_SRC, "out", &[EmitView::Glb]);
    assert!(res.is_ok(), "emit failed: {res:?}");
    let bytes = session.fs().read("out/crank.glb").unwrap_or_default();
    assert!(validate_glb(&bytes).is_ok());

    let len_bytes: [u8; 4] = bytes
        .get(GLB_HEADER_SIZE..GLB_HEADER_SIZE + 4)
        .and_then(|s| s.try_into().ok())
        .unwrap_or([0, 0, 0, 0]);
    let type_bytes: [u8; 4] = bytes
        .get(GLB_HEADER_SIZE + 4..GLB_HEADER_SIZE + GLB_CHUNK_HEADER_SIZE)
        .and_then(|s| s.try_into().ok())
        .unwrap_or([0, 0, 0, 0]);
    assert_eq!(u32::from_le_bytes(type_bytes), GLB_CHUNK_JSON);
    let len = u32::from_le_bytes(len_bytes);
    let start = GLB_HEADER_SIZE + GLB_CHUNK_HEADER_SIZE;
    let end = start.saturating_add(usize::try_from(len).unwrap_or(0));
    let json = String::from_utf8_lossy(bytes.get(start..end).unwrap_or(&[])).into_owned();
    assert!(json.contains("\"pbrMetallicRoughness\""), "{json}");
    assert!(json.contains("\"GX15\""), "{json}");
    assert!(json.contains("\"C45\""), "{json}");
    assert!(json.contains("\"name\":\"motion\""), "{json}");
    assert!(json.contains("\"name\":\"explode\""), "{json}");
    assert!(json.contains("\"topo_id\":"), "{json}");
    assert!(json.contains("\"source_file\":\"crank.arcl\""), "{json}");
}
