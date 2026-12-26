use super::*;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn write_temp_arc(tag: &str, src: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("arc_visual_{tag}_{nanos}"));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("design.arcl");
    std::fs::write(&path, src).expect("write arc");
    path
}

#[test]
fn visual_tools_end_to_end_on_simple_part() {
    let src_a = "arc 0.1.0\npart block {\n  body = cylinder { d = 50 mm, length = 80 mm }\n}\n";
    let src_b = "arc 0.1.0\npart block {\n  body = cylinder { d = 50 mm, length = 100 mm }\n}\n";
    let path_a = write_temp_arc("a", src_a);
    let path_b = write_temp_arc("b", src_b);
    let sa = path_a.to_str().expect("utf8 path a");
    let sb = path_b.to_str().expect("utf8 path b");

    let (crops_txt, ok) = crops_report(sa, Output::Text).expect("crops text");
    assert!(ok && crops_txt.contains("crops:"));
    let (crops_json, ok) = crops_report(sa, Output::Json).expect("crops json");
    assert!(ok && crops_json.contains("rect_px"));

    let (risk_txt, ok) = risk_zones_report(sa, Output::Text).expect("risk text");
    assert!(ok && risk_txt.contains("risk-zones:"));

    let (fit_txt, ok) = sheet_fit_report(sa, Output::Text).expect("sheet-fit text");
    assert!(ok && fit_txt.contains("sheet-fit:"));

    let (where_txt, ok) = where_drawn_report(sa, "body", Output::Text).expect("where-drawn text");
    assert!(ok && (where_txt.contains("view ") || where_txt.contains("no match")));

    let (fast_txt, _) = fast_check_report(sa, Output::Text).expect("fast-check text");
    assert!(fast_txt.contains("fast-check:"));

    let (ovl_txt, ok) = overlay_diff_report(sa, sb, Output::Text).expect("overlay text");
    assert!(ok && ovl_txt.contains("overlay:"));

    let mut blank = Sheet::blank(1.0);
    let rep = declutter_sheet(&mut blank);
    assert_eq!(rep.moved_dims, 0);

    std::fs::remove_file(&path_a).expect("remove temp file a");
    std::fs::remove_file(&path_b).expect("remove temp file b");
    if let Some(p) = path_a.parent() {
        std::fs::remove_dir_all(p).expect("remove temp dir a");
    }
    if let Some(p) = path_b.parent() {
        std::fs::remove_dir_all(p).expect("remove temp dir b");
    }
}
