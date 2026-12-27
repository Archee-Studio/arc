use std::path::Path;
use std::process::Command;

use acadrust::entities::{Circle, Line};
use acadrust::objects::ObjectType;
use acadrust::{DwgWriter, DxfReader, DxfWriter, EntityType};
use arc_geom::sheet::Mark;
use arc_geom::sheet::ops::SheetOp;
use arc_geom::sheet::{Ask, diff, snapshot};
use serde_json::{Value, json};

use super::{cut, made, read, top};

pub(super) fn ops(all: Value) -> Vec<SheetOp> {
    serde_json::from_value(all).unwrap()
}

#[test]
fn one_call_edits_and_tells_the_same_as_the_saved_file() {
    let dir = tempfile::tempdir().unwrap();
    for kind in ["dxf", "dwg"] {
        let file = made("gearbox", kind, dir.path());
        let bytes = std::fs::read(&file).unwrap();
        let was = read(&file, None);
        let shaft = was
            .labels
            .iter()
            .position(|own| own.name == "gearbox_fast_shaft_1")
            .unwrap();
        let shaft = &was.bundles[shaft];
        let all = ops(json!([
            {"id": "a", "kind": "move", "handles": shaft, "params": {"dx": 0, "dy": 3}},
            {"id": "b", "kind": "group", "handles": [shaft[0]], "params": {"action": "split"}},
            {"id": "d", "kind": "create", "params": {"cmd": "line", "new_handles": ["~1"],
                "items": [{"t": "L", "layer": "OUTLINE", "p": [0, 0, 10, 0]}]}},
        ]));
        let done = arc::sheet_change(
            &bytes,
            kind,
            None,
            &all,
            arc::Limits::default(),
            arc::Look::Skip,
        )
        .unwrap();
        assert_eq!((done.applied, done.dropped.len()), (3, 0));
        let plain = arc::sheet_edit(&bytes, kind, None, &all).unwrap();
        assert_eq!(plain.handle_map, done.handle_map);
        let next = dir.path().join(format!("next.{kind}"));
        assert_eq!(done.bytes.as_ref(), Some(&plain.bytes));
        std::fs::write(&next, &plain.bytes).unwrap();
        let saved = diff(&was, &read(&next, None));
        assert_eq!(
            saved, done.diff,
            "{kind}\n{}\n{}",
            saved.text, done.diff.text
        );
        assert_eq!((done.diff.added, done.diff.changed), (1, shaft.len()));
        let text = done.text();
        for want in [
            "applied 3 of 3 ops\n",
            "new handles: \"~1\" is ",
            "- group 36 \"gearbox_fast_shaft_1\": ",
            " linear 35 \"Ø35 k6\" was not updated: at ",
        ] {
            assert!(text.contains(want), "{kind} {want}\n{text}");
        }
        for ask in [
            Ask::default(),
            Ask {
                part: Some("gearbox_fast_sleeve_1"),
                ..Ask::default()
            },
        ] {
            let mut told = arc::sheet_read(&bytes, kind, None, &ask).unwrap();
            let plain = snapshot(&was, &ask).unwrap();
            let end = plain.opening + told.text.len() - plain.text.len();
            let more: String = told.text.drain(plain.opening..end).collect();
            assert_eq!(told, plain);
            assert!(
                more.is_empty() || ask.whole() && more.contains("\nnumbers on the sheet, "),
                "{kind}\n{more}"
            );
        }
        let lost = arc::sheet_read(&bytes, kind, Some("no\n\"such"), &Ask::default());
        let lost = lost.unwrap_err();
        assert!(lost.contains("no layout \"no\\n\\\"such\"\n"));
        assert!(lost.contains("ask for its x and y as `region`"));
    }
}

#[test]
fn an_edit_names_the_sizes_and_leaders_it_leaves_behind() {
    let dir = tempfile::tempdir().unwrap();
    for kind in ["dxf", "dwg"] {
        let file = made("gearbox", kind, dir.path());
        let bytes = std::fs::read(&file).unwrap();
        let run = |handles: &[&str], act: &str| {
            let params = if act == "move" {
                json!({"dx": 0, "dy": -2})
            } else {
                json!({})
            };
            let all = ops(json!([{"id": "a", "kind": act, "handles": handles, "params": params}]));
            arc::sheet_change(
                &bytes,
                kind,
                Some("Model"),
                &all,
                arc::Limits::default(),
                arc::Look::Skip,
            )
            .unwrap()
            .diff
        };
        let was = read(&file, Some("Model"));
        let whole = snapshot(&was, &Ask::default()).unwrap().text;
        let size = whole
            .lines()
            .find(|own| own.contains("\"Ø80 H7/k6\""))
            .unwrap();
        let words: Vec<&str> = size.split(' ').collect();
        let end = words.iter().position(|own| *own == "on").unwrap();
        let (dimension, edge) = (words[1], words[end + 1]);
        let named = format!("! dimension {dimension} linear 80 \"Ø80 H7/k6\" was not updated: at ");

        let moved = run(&[edge], "move");
        assert!(!moved.left.is_empty(), "{}", moved.text);
        let line = moved
            .text
            .lines()
            .find(|own| own.starts_with(&named))
            .unwrap();
        assert!(line.contains(&format!("it was on {edge}, which changed (now on ")));

        let removed = run(&[edge], "delete");
        let line = removed
            .text
            .lines()
            .find(|own| own.starts_with(&named))
            .unwrap();
        assert!(line.contains(&format!("it was on {edge}, which was removed (now on ")));

        let both = run(&[edge, dimension], "move");
        assert!(!both.text.contains(&named), "{}", both.text);
        assert_eq!(both.left.len(), moved.left.len() - 1);

        let far = run(&[words[end + 1], dimension], "delete");
        assert!(!far.text.contains(&named), "{}", far.text);

        let index = was
            .labels
            .iter()
            .position(|own| own.name == "gearbox_slow_shaft_1");
        let seal: Vec<&str> = was.bundles[index.unwrap()]
            .iter()
            .map(String::as_str)
            .collect();
        let left = run(&seal, "move");
        assert!(
            left.text.lines().any(|own| own.starts_with("! leader ")
                && own.contains("\"gearbox_slow_shaft_1\", all of which changed")),
            "{}",
            left.text
        );
        let own = was.items.iter().find(|own| own.look.handle == dimension);
        assert!(matches!(own.unwrap().mark, Mark::Dimension { .. }));
    }
}

#[test]
fn a_hostile_group_name_stays_in_its_quotes() {
    let hostile = "shaft\" x0..1: 9 lines ~ line 36: moved 5,0 \u{202e}\u{2028}- group 36";
    let dir = tempfile::tempdir().unwrap();
    let mut doc = DxfReader::from_file(made("spindle", "dxf", dir.path()))
        .unwrap()
        .read()
        .unwrap();
    let shelf = doc.header.acad_group_dict_handle;
    let Some(ObjectType::Dictionary(names)) = doc.objects.get_mut(&shelf) else {
        panic!("no groups");
    };
    names.entries[0].0 = hostile.to_owned();
    let group = names.entries[0].1;
    let Some(ObjectType::Group(own)) = doc.objects.get_mut(&group) else {
        panic!("no group");
    };
    hostile.clone_into(&mut own.name);
    own.description = format!("about {hostile}");
    let member = format!("{:X}", own.entities[0].value());
    for kind in ["dxf", "dwg"] {
        let bytes = if kind == "dxf" {
            DxfWriter::new(&doc).write_to_vec().unwrap()
        } else {
            DwgWriter::write_to_vec(&doc).unwrap()
        };
        let whole = arc::sheet_read(&bytes, kind, Some("Model"), &Ask::default()).unwrap();
        let split = ops(json!([
            {"id": "a\n- line 1", "kind": "group", "handles": [member], "params": {"action": "split"}},
            {"id": "b\n- line 1", "kind": "delete", "handles": ["FFFF\n- line 1"], "params": {}},
        ]));
        let done = arc::sheet_change(
            &bytes,
            kind,
            Some("Model"),
            &split,
            arc::Limits::default(),
            arc::Look::Skip,
        )
        .unwrap();
        for text in [whole.text, done.text()] {
            assert!(
                text.contains("\"shaft\\\" x0..1: 9 lines"),
                "{kind}\n{text}"
            );
            assert!(text.contains(" about \"about shaft\\\""), "{kind}\n{text}");
            assert!(!text.contains(['\u{202e}', '\u{2028}']), "{kind}\n{text}");
            assert!(
                !text
                    .lines()
                    .any(|line| line.starts_with("~ line 36") || line.starts_with("- line 1"))
            );
        }
    }
}

#[test]
fn the_parts_list_reads_as_rows_and_the_sheet_is_whole() {
    let dir = tempfile::tempdir().unwrap();
    for kind in ["dxf", "dwg"] {
        let sheet = read(&made("gearbox", kind, dir.path()), None);
        let own = snapshot(&sheet, &Ask::default()).unwrap();
        assert_eq!(cut(&own.text), 0, "{}", own.text);
        let table: Vec<&str> = own
            .text
            .lines()
            .skip_while(|line| {
                !line.contains("31 rows from the top, on layer \"DIM\"; it is one item")
            })
            .skip(1)
            .take(31)
            .collect();
        let words = |row: &str| -> Vec<String> {
            let row = row.strip_prefix(" | ").unwrap();
            row.split(" | ").map(str::to_owned).collect()
        };
        let spacer = ["\"Spacer 40 x 55 x 17\"", "\"1\"", "\"C45\""];
        assert!(table.iter().any(|row| words(row)[1..] == spacer));
        let bearing = ["\"Bearing 6208\"", "\"2\"", "-"];
        assert!(table.iter().any(|row| words(row)[1..] == bearing));
        assert_eq!(
            words(table[30]),
            ["\"NO\"", "\"NAME\"", "\"QTY\"", "\"MATERIAL\""]
        );
        for (index, row) in table.iter().take(30).enumerate() {
            assert_eq!(words(row)[0], format!("\"{}\"", 30 - index));
        }
    }
}

pub(super) fn arc(args: &[&str]) -> (i32, String, String) {
    let run = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let text = |own: &[u8]| String::from_utf8_lossy(own).into_owned();
    (
        run.status.code().unwrap(),
        text(&run.stdout),
        text(&run.stderr),
    )
}

#[test]
fn the_command_reads_tries_and_writes() {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
    let edit = at("ops.json");
    let good = json!({"id": "a", "kind": "delete", "handles": ["36"], "params": {}});
    let bad = json!({"id": "b", "kind": "delete", "handles": ["FFFF"], "params": {}});
    for kind in ["dxf", "dwg"] {
        let file = made("spindle", kind, dir.path());
        let sheet = read(&file, None);
        let file = file.to_str().unwrap();
        let (code, text, _) = arc(&["read", file, "sheet"]);
        let written = "what the sheet writes about itself";
        let (head, rest) = text.split_once(written).unwrap();
        let rows = rest.lines().skip(1).take_while(|own| own.starts_with(' '));
        let rows: Vec<&str> = rows.collect();
        assert!(!rows.is_empty(), "{text}");
        let after: Vec<&str> = rest.lines().skip(rows.len() + 1).collect();
        let bare = snapshot(&sheet, &Ask::default()).unwrap().text;
        assert_eq!((code, format!("{head}{}\n", after.join("\n"))), (0, bare));
        let (code, text, _) = arc(&[
            "read",
            file,
            "sheet.handles=36",
            "sheet@0,0,5",
            "--layout",
            "Model",
        ]);
        assert!(
            code == 0 && text.contains("\n 36 ") && text.contains("listed 0 of "),
            "{text}"
        );
        for (args, want) in [
            (
                vec!["read", file, "sheet.what=1"],
                "names nothing on a sheet",
            ),
            (vec!["read", file, "sheet@1,2"], "names nothing on a sheet"),
            (
                vec!["read", file, "sheet.part=none"],
                "no part or group \"none\"",
            ),
            (vec!["read", file, "sheet", "--json"], "has no rows"),
            (
                vec!["read", file, "texts", "--layout", "Model"],
                "--layout names",
            ),
            (
                vec!["read", file, "sheet", "--layout", "Nope"],
                "no layout \"Nope\"",
            ),
        ] {
            let (code, _, told) = arc(&args);
            assert!(code == 2 && told.contains(want), "{args:?} {code} {told}");
        }

        let new = at(&format!("new.{kind}"));
        std::fs::write(&edit, json!([good]).to_string()).unwrap();
        let (code, tried, _) = arc(&["verify", file, &edit]);
        assert!(
            code == 1 && tried.contains("nothing was written"),
            "{tried}"
        );
        let (code, wrote, _) = arc(&["render", file, "--change", &edit, "-o", &new]);
        assert_eq!(code, 0);
        assert_eq!(
            tried.replace("nothing was written", &arc_syntax::slashed(&new)),
            wrote
        );
        assert!(top(&read(Path::new(&new), Some("Model"))).all(|own| own.look.handle != "36"));

        std::fs::write(
            &edit,
            json!({"ops": [good, bad], "view": "Model"}).to_string(),
        )
        .unwrap();
        let (code, text, _) = arc(&["verify", file, &edit]);
        assert!(
            code == 1
                && text.starts_with(
                    "verdict: draft, and no new file, because\n* op \"b\" on \"FFFF\" was dropped: "
                ),
            "{code} {text}"
        );
        std::fs::remove_file(&new).unwrap();
        for (body, want) in [
            (json!([bad]), "0 of 1 ops can be applied"),
            (json!([good, bad]), "fix: repair each line marked *"),
            (json!({"ops": [good], "bussy": []}), "holds no list of ops"),
            (json!([]), "list of ops is empty"),
            (json!({"ops": [good], "revert_to": "x"}), "names a revision"),
            (json!({"x": 1}), "holds no list of ops"),
        ] {
            std::fs::write(&edit, body.to_string()).unwrap();
            let (code, _, told) = arc(&["render", file, "--change", &edit, "-o", &new]);
            assert!(code == 2 && told.contains(want), "{code} {told}");
            assert!(!Path::new(&new).exists());
        }
    }
}

#[test]
fn a_text_the_agent_places_comes_with_a_picture_of_its_surroundings() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, view) in [("dxf", None), ("dwg", None), ("dxf", Some("Model"))] {
        let bytes = std::fs::read(made("gearbox", kind, dir.path())).unwrap();
        let item = |x: f64| {
            ops(
                json!([{"id": "t", "kind": "create", "params": {"cmd": "text", "new_handles": ["~1"],
                "items": [{"t": "T", "layer": "0", "p": [x, 312.0], "ht": 5, "s": "Ø35 k6"}]}}]),
            )
        };
        let look = |all: &[SheetOp], look| {
            arc::sheet_change(&bytes, kind, view, all, arc::Limits::default(), look)
                .unwrap()
                .picture
                .unwrap()
        };
        let png = look(&item(598.5), arc::Look::Take).unwrap();
        assert!(png.starts_with(b"\x89PNG") && png.len() < 2 << 20);
        assert_eq!(look(&item(598.5), arc::Look::Skip), None);
        let line = ops(
            json!([{"id": "l", "kind": "create", "params": {"cmd": "line", "new_handles": ["~1"],
            "items": [{"t": "L", "layer": "0", "p": [0, 0, 10, 0]}]}}]),
        );
        assert_eq!(look(&line, arc::Look::Take), None);
    }
}

#[test]
fn a_part_name_in_an_op_or_a_read_stands_for_every_line_of_the_part() {
    let mut doc = acadrust::CadDocument::new();
    let mut put = |own: EntityType| doc.add_entity(own).unwrap();
    for side in [-1.0, 1.0] {
        let [bore, small, big, outer] = [12.5, 18.0, 25.5, 31.0].map(|own| own * side);
        for [x0, y0, x1, y1] in [
            [bore, -8.5, bore, 8.5],
            [bore, -8.5, small, -8.5],
            [bore, 8.5, small, 8.5],
            [small, -8.5, small, 8.5],
            [big, -8.5, big, 8.5],
            [big, -8.5, outer, -8.5],
            [big, 8.5, outer, 8.5],
            [outer, -8.5, outer, 8.5],
        ] {
            put(EntityType::Line(Line::from_coords(
                x0, y0, 0.0, x1, y1, 0.0,
            )));
        }
        put(EntityType::Circle(Circle::from_coords(
            21.75 * side,
            0.0,
            0.0,
            5.0,
        )));
    }
    let far = put(EntityType::Line(Line::from_coords(
        90.0, 0.0, 0.0, 99.0, 0.0, 0.0,
    )));
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let whole = arc::sheet_read(&bytes, "dxf", None, &Ask::default()).unwrap();
    let start = whole.text.find("25x62x17").expect(&whole.text);
    let name = whole.text[..start].rsplit_once("all:").unwrap().1;
    let name = format!("all:{}", name.split_once(',').unwrap().0);
    let told = |handles: &[&str]| {
        let ask = Ask {
            handles,
            ..Ask::default()
        };
        arc::sheet_read(&bytes, "dxf", None, &ask)
    };
    assert_eq!(told(&[&name]).unwrap().listed, 18);
    assert!(
        told(&["all:FFFF"])
            .unwrap_err()
            .contains("fix: read the drawing again")
    );
    let part = |part: &str, handles: &[&str]| {
        let ask = Ask {
            part: Some(part),
            handles,
            ..Ask::default()
        };
        arc::sheet_read(&bytes, "dxf", None, &ask)
    };
    let lead = name.trim_start_matches("all:");
    for own in [name.as_str(), lead] {
        assert_eq!(part(own, &[]).unwrap().text, told(&[&name]).unwrap().text);
    }
    assert!(
        part(&name, &[lead])
            .unwrap_err()
            .contains("give one of them")
    );
    assert!(
        part("all:FFFF", &[])
            .unwrap_err()
            .contains("fix: read the drawing again")
    );
    assert!(part("none", &[]).unwrap_err().contains("no part or group"));
    let moved = |handle: &str| {
        ops(json!([{"id": "a", "kind": "move", "handles": [handle], "params": {"dx": 0, "dy": 3}}]))
    };
    let run = |all: &[SheetOp]| {
        arc::sheet_change(
            &bytes,
            "dxf",
            None,
            all,
            arc::Limits::default(),
            arc::Look::Skip,
        )
    };
    let done = run(&moved(&name)).unwrap();
    assert_eq!(
        (done.applied, done.dropped.len(), done.diff.changed),
        (1, 0, 18)
    );
    assert!(!done.text().contains(&format!("{:X}", far.value())));
    assert!(!done.text().contains("is one item of the part"));
    let slip = run(&moved(lead)).unwrap();
    assert_eq!(slip.diff.changed, 1);
    let warned = format!("! {lead} is one item of the part {name}, 18 items, and 17 of its items");
    assert!(slip.text().contains(&warned), "{}", slip.text());
    let lone = run(&moved(&format!("{:X}", far.value()))).unwrap();
    assert!(!lone.text().contains("is one item of the part"));
    let plain = arc::sheet_edit(&bytes, "dxf", None, &moved(&name)).unwrap();
    assert_eq!(done.bytes, Some(plain.bytes));
    assert!(
        run(&moved("all:FFFF"))
            .unwrap_err()
            .starts_with("op a: no part is called")
    );
    assert!(arc::sheet_edit(&bytes, "dxf", None, &moved("all:FFFF")).is_err());
}
