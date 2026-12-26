use std::path::{Path, PathBuf};
use std::process::Command;

use arc_geom::sheet::Mark;
use arc_geom::sheet::ops::SheetOp;

use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, EntityType};

const SHAFT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parts/shaft.arcl");
const SPINDLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parts/spindle.arcl");
const GEARBOX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parts/gearbox.arcl");

fn made(source: &str, kind: &str, dir: &Path) -> PathBuf {
    let out = dir.join(format!("sheet.{kind}"));
    let run = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["render", source, "--to", kind, "-o"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    out
}

fn seen(file: &Path) -> (usize, usize) {
    let model = arc_drawing::scene(file, Some("Model")).unwrap().unwrap();
    let paper = model.views.iter().find(|name| *name != "Model").unwrap();
    let sheet = arc_drawing::scene(file, Some(paper)).unwrap().unwrap();
    assert!(!model.items.is_empty());
    assert_eq!(
        sheet.model.as_ref().map_or(0, Vec::len),
        model.items.len(),
        "{}",
        file.display()
    );
    (sheet.viewports.len(), model.items.len())
}

fn read(file: &Path) -> CadDocument {
    if file.extension().is_some_and(|kind| kind == "dwg") {
        DwgReader::from_file(file).unwrap().read().unwrap()
    } else {
        DxfReader::from_file(file).unwrap().read().unwrap()
    }
}

fn numbers(doc: &CadDocument) -> Vec<(i16, bool)> {
    doc.entities()
        .filter_map(|entity| match entity {
            EntityType::Viewport(port) => Some((port.id, port.status.locked)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_paper_sheet_shows_the_model_in_dwg_and_dxf_at_any_scale() {
    let dir = tempfile::tempdir().unwrap();
    for source in [SHAFT, GEARBOX] {
        for kind in ["dxf", "dwg"] {
            let file = made(source, kind, dir.path());
            assert_eq!(
                numbers(&read(&file)),
                [(1, false), (2, true)],
                "{source} {kind}"
            );
            assert_eq!(seen(&file).0, 1, "{source} {kind}");
        }
    }
}

#[test]
fn a_sheet_written_without_its_own_viewport_still_shows_the_model() {
    let dir = tempfile::tempdir().unwrap();
    for source in [SHAFT, GEARBOX] {
        for kind in ["dxf", "dwg"] {
            let file = made(source, kind, dir.path());
            let mut doc = read(&file);
            let paper = doc
                .entities()
                .find(|entity| matches!(entity, EntityType::Viewport(port) if port.id == 1))
                .map(|entity| entity.common().handle)
                .unwrap();
            doc.remove_entity(paper).unwrap();
            if kind == "dwg" {
                DwgWriter::write_to_file(&file, &doc).unwrap();
            } else {
                DxfWriter::new(&doc).write_to_file(&file).unwrap();
            }
            assert_eq!(numbers(&read(&file)).len(), 1, "{source} {kind}");
            assert_eq!(seen(&file).0, 1, "{source} {kind}");
        }
    }
}

#[test]
fn a_tolerance_frame_reaches_the_page_as_one_item() {
    let dir = tempfile::tempdir().unwrap();
    for kind in ["dxf", "dwg"] {
        let file = made(SPINDLE, kind, dir.path());
        let sheet = arc_drawing::scene(&file, Some("Model")).unwrap().unwrap();
        assert!(sheet.skipped.is_empty(), "{:?}", sheet.skipped);
        let mut told = Vec::new();
        for item in &sheet.items {
            if let Mark::Dimension {
                block,
                kind: 7,
                text,
                ..
            } = &item.mark
            {
                let drawn = sheet.blocks.iter().find(|own| own.name == *block).unwrap();
                let lines = drawn.items.iter().filter(|own| {
                    matches!(own.mark, Mark::Line(_)) && own.look.layer == item.look.layer
                });
                assert!(lines.count() >= 6);
                assert!(
                    drawn
                        .items
                        .iter()
                        .any(|own| matches!(own.mark, Mark::Text(_)))
                );
                told.push(text.clone().unwrap());
            }
        }
        assert_eq!(told.len(), 2, "{told:?}");
        assert!(
            told[0] == "↗ | 0.02 | A-B" && told[1] == "⊥ | 0.03 | A",
            "{told:?}"
        );
    }
}

#[test]
fn a_tolerance_frame_can_be_deleted_from_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let file = made(SPINDLE, "dwg", dir.path());
    let frames = |file: &Path| -> Vec<String> {
        let sheet = arc_drawing::scene(file, Some("Model")).unwrap().unwrap();
        sheet
            .items
            .iter()
            .filter(|item| matches!(item.mark, Mark::Dimension { kind: 7, .. }))
            .map(|item| item.look.handle.clone())
            .collect()
    };
    let before = frames(&file);
    let op = serde_json::from_value(serde_json::json!({
        "id": "one", "kind": "delete", "handles": [before[0]], "params": {}
    }))
    .unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let edited = arc::sheet_edit(&bytes, "dwg", Some("Model"), &[op]).unwrap();
    std::fs::write(&file, edited.bytes).unwrap();
    assert_eq!(frames(&file), before[1..]);
}

#[test]
fn a_part_group_its_dashes_and_its_pointers_reach_the_page() {
    let dir = tempfile::tempdir().unwrap();
    for kind in ["dxf", "dwg"] {
        let file = made(GEARBOX, kind, dir.path());
        for page in ["Model", "sheet"] {
            let model = arc_drawing::scene(&file, Some("Model")).unwrap().unwrap();
            let paper = model.views.iter().find(|name| *name != "Model").unwrap();
            let name = if page == "Model" { page } else { paper };
            let sheet = arc_drawing::scene(&file, Some(name)).unwrap().unwrap();
            let handles: std::collections::HashSet<&str> = sheet
                .entities()
                .map(|item| item.look.handle.as_str())
                .collect();
            assert!(sheet.bundles.len() > 5, "{}", sheet.bundles.len());
            assert!(
                sheet
                    .bundles
                    .iter()
                    .flatten()
                    .all(|one| handles.contains(one.as_str()))
            );
            for layer in &sheet.layers {
                if ["CENTER", "HIDDEN"].contains(&layer.name.as_str()) {
                    let line = layer.linetype.to_uppercase();
                    let own = sheet.linetypes.iter().find(|(name, _)| *name == line);
                    let whole: f64 = own.unwrap().1.iter().map(|part| part.abs()).sum();
                    assert!((4.0..80.0).contains(&whole), "{line} {whole}");
                }
            }
            assert!(!sheet.paper_dashes);
            let dots = sheet.entities().filter_map(|item| match &item.mark {
                Mark::Dimension {
                    block, kind: 10, ..
                } => sheet.blocks.iter().find(|own| own.name == *block),
                _ => None,
            });
            let dots: Vec<_> = dots.collect();
            assert!(!dots.is_empty());
            for dot in dots {
                assert!(
                    dot.items
                        .iter()
                        .any(|own| matches!(own.mark, Mark::Solid(_)))
                );
                assert!(
                    dot.items
                        .iter()
                        .any(|own| !matches!(own.mark, Mark::Solid(_)))
                );
            }
        }
    }
}

fn edited(file: &Path, op: serde_json::Value) {
    let kind = file.extension().unwrap().to_str().unwrap().to_owned();
    let op = serde_json::from_value(op).unwrap();
    let bytes = std::fs::read(file).unwrap();
    let out = arc::sheet_edit(&bytes, &kind, Some("Model"), &[op]).unwrap();
    std::fs::write(file, out.bytes).unwrap();
}

fn model(file: &Path) -> arc_geom::sheet::Sheet {
    arc_drawing::scene(file, Some("Model")).unwrap().unwrap()
}

fn grouped<'s>(sheet: &'s arc_geom::sheet::Sheet, member: &str) -> Option<&'s Vec<String>> {
    let mut all = sheet.bundles.iter();
    all.find(|own| own.iter().any(|one| one == member))
}

#[test]
fn a_part_holds_its_center_lines_and_its_hatches() {
    let dir = tempfile::tempdir().unwrap();
    for kind in ["dxf", "dwg"] {
        let sheet = model(&made(GEARBOX, kind, dir.path()));
        for layer in ["CENTER", "HATCH"] {
            let on = |item: &&arc_geom::sheet::Item| {
                sheet.layers[usize::try_from(item.look.layer).unwrap()]
                    .name
                    .eq_ignore_ascii_case(layer)
            };
            let all: Vec<_> = sheet.items.iter().filter(on).collect();
            let held = all
                .iter()
                .filter(|item| grouped(&sheet, &item.look.handle).is_some())
                .count();
            let least = if layer == "CENTER" { 10 } else { 9 };
            assert!(
                held * 10 >= all.len() * least && held > 0,
                "{layer} {held} of {}",
                all.len()
            );
        }
        let mut seen = std::collections::HashSet::new();
        assert!(sheet.bundles.iter().flatten().all(|one| seen.insert(one)));
    }
}

#[test]
fn a_group_lives_through_a_cut_and_a_delete_and_comes_apart_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    for kind in ["dxf", "dwg"] {
        let file = made(GEARBOX, kind, dir.path());
        let sheet = model(&file);
        let (own, line) = sheet
            .bundles
            .iter()
            .filter(|own| own.len() > 4)
            .find_map(|own| {
                let mut items = sheet.items.iter();
                let item = items.find(|item| {
                    own.contains(&item.look.handle) && matches!(item.mark, Mark::Line(_))
                })?;
                Some((own.clone(), item))
            })
            .unwrap();
        let Mark::Line(p) = &line.mark else {
            unreachable!()
        };
        let handle = line.look.handle.clone();
        let spot = |t: f64| (p[0] + (p[2] - p[0]) * t, p[1] + (p[3] - p[1]) * t);
        let (dx, dy) = (p[2] - p[0], p[3] - p[1]);
        let edges: Vec<_> = [0.4, 0.6]
            .iter()
            .map(|t| {
                let (x, y) = spot(*t);
                serde_json::json!({"t": "L", "layer": "0", "p": [x - dy, y + dx, x + dy, y - dx]})
            })
            .collect();
        let known: std::collections::HashSet<String> = sheet
            .items
            .iter()
            .map(|item| item.look.handle.clone())
            .collect();
        edited(
            &file,
            serde_json::json!({"id": "a", "kind": "create", "handles": [], "params": {
                "cmd": "line", "items": edges, "new_handles": ["~a.0", "~a.1"]
            }}),
        );
        let fresh: Vec<String> = model(&file)
            .items
            .iter()
            .map(|item| item.look.handle.clone())
            .filter(|one| !known.contains(one))
            .collect();
        assert_eq!(fresh.len(), 2);
        let (x, y) = spot(0.5);
        edited(
            &file,
            serde_json::json!({"id": "b", "kind": "replace", "handles": [handle], "params": {
                "cmd": "trim", "edges": fresh, "new_handles": ["~b.0"], "x": x, "y": y
            }}),
        );
        let cut = model(&file);
        let now = grouped(&cut, &handle).unwrap();
        assert_eq!(now.len(), own.len() + 1, "{kind}");
        assert!(own.iter().all(|one| now.contains(one)));
        let groups = cut.bundles.len();

        edited(
            &file,
            serde_json::json!({"id": "c", "kind": "delete", "handles": [handle], "params": {}}),
        );
        let less = model(&file);
        let other = own.iter().find(|one| **one != handle).unwrap();
        assert_eq!(grouped(&less, other).unwrap().len(), own.len());
        assert!(grouped(&less, &handle).is_none());

        let members = grouped(&less, other).unwrap().clone();
        let copies: Vec<String> = (0..members.len()).map(|n| format!("~d.{n}")).collect();
        edited(
            &file,
            serde_json::json!({"id": "d", "kind": "copy", "handles": members, "params": {
                "dx": 500.0, "dy": 0.0, "new_handles": copies
            }}),
        );
        assert_eq!(model(&file).bundles.len(), groups + 1);

        edited(
            &file,
            serde_json::json!({"id": "e", "kind": "group", "handles": [other], "params": {"action": "split"}}),
        );
        let apart = model(&file);
        assert!(grouped(&apart, other).is_none());
        assert_eq!(apart.bundles.len(), groups);
        assert!(
            members
                .iter()
                .all(|one| apart.items.iter().any(|item| item.look.handle == *one))
        );

        edited(
            &file,
            serde_json::json!({"id": "f", "kind": "group", "handles": members, "params": {"action": "make"}}),
        );
        assert_eq!(grouped(&model(&file), other).unwrap().len(), members.len());
    }
}

#[test]
fn a_create_that_says_its_place_goes_there_and_one_that_does_not_goes_into_the_viewport() {
    let dir = tempfile::tempdir().unwrap();
    let file = made(GEARBOX, "dxf", dir.path());
    let bytes = std::fs::read(&file).unwrap();
    let port = {
        let doc = read(&file);
        let found = doc.entities().find_map(|entity| match entity {
            EntityType::Viewport(port) if port.id > 1 => Some(port.center),
            _ => None,
        });
        found.unwrap()
    };
    let line = [port.x, port.y, port.x + 5.0, port.y];
    for (on, inside) in [(None, true), (Some("model"), true), (Some("sheet"), false)] {
        let mut params = serde_json::json!({
            "cmd": "restore",
            "items": [{"t": "L", "layer": "0", "p": line}],
            "new_handles": ["~1.0"],
        });
        if let Some(on) = on {
            params["on"] = on.into();
        }
        let ops = serde_json::from_value::<Vec<SheetOp>>(serde_json::json!([
            {"id": "1", "author": "user", "kind": "create", "handles": [], "params": params}
        ]))
        .unwrap();
        let edited = arc::sheet_edit(&bytes, "dxf", None, &ops).unwrap();
        assert!(edited.dropped.is_empty(), "{on:?} {:?}", edited.dropped);
        let doc = DxfReader::from_reader(std::io::Cursor::new(edited.bytes))
            .unwrap()
            .read()
            .unwrap();
        let handle = u64::from_str_radix(&edited.handle_map["~1.0"], 16).unwrap();
        let drawn = doc.get_entity(handle.into()).unwrap();
        let model = doc.header.model_space_block_handle;
        assert_eq!(drawn.common().owner_handle == model, inside, "{on:?}");
        let EntityType::Line(drawn) = drawn else {
            panic!("not a line")
        };
        let kept = (drawn.start.x - line[0]).abs() < 1e-6 && (drawn.end.x - line[2]).abs() < 1e-6;
        assert_eq!(kept, on.is_some(), "{on:?}");
    }
}
