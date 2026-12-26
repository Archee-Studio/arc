use acadrust::entities::{Circle, EntityType, Line};
use acadrust::{CadDocument, DxfWriter, Vector3};
use arc::{Changed, Doubt, SheetCheck, Verdict};
use arc_geom::sheet::{Item, Mark, Sheet};
use serde_json::{Value, json};

use super::agent::{arc, ops};
use super::{made, read};

struct Desk {
    kind: &'static str,
    bytes: Vec<u8>,
    sheet: Sheet,
    _dir: tempfile::TempDir,
}

fn desks() -> impl Iterator<Item = Desk> {
    ["dxf", "dwg"].into_iter().map(|kind| {
        let dir = tempfile::tempdir().unwrap();
        let file = made("gearbox", kind, dir.path());
        Desk {
            kind,
            bytes: std::fs::read(&file).unwrap(),
            sheet: read(&file, Some("Model")),
            _dir: dir,
        }
    })
}

impl Desk {
    fn run(&self, all: Value, busy: &[&str]) -> Changed {
        arc::sheet_change(
            &self.bytes,
            self.kind,
            Some("Model"),
            &ops(all),
            arc::Limits { busy, area: None },
            arc::Look::Skip,
        )
        .unwrap()
    }

    fn item(&self, wanted: impl Fn(&Item) -> bool) -> &str {
        let mut all = self.sheet.items.iter();
        &all.find(|own| wanted(own)).unwrap().look.handle
    }

    fn size(&self, says: &str) -> &str {
        self.item(|own| {
            matches!(&own.mark, Mark::Dimension { text: Some(text), .. } if text.contains(says))
        })
    }
}

fn step(kind: &str, handles: &[&str], params: Value) -> Value {
    json!({"id": kind, "kind": kind, "handles": handles, "params": params})
}

fn down(handles: &[&str]) -> Value {
    step("move", handles, json!({"dx": 0, "dy": -3}))
}

fn line() -> Value {
    json!({"id": "new", "kind": "create", "params": {"cmd": "line", "new_handles": ["~1"],
        "items": [{"t": "L", "layer": "OUTLINE", "p": [0, 0, 10, 0]}]}})
}

fn failed(own: &Changed) -> Vec<SheetCheck> {
    let all = own.verdict.doubts().iter().filter_map(|own| match own {
        Doubt::Failed { check, .. } => Some(*check),
        _ => None,
    });
    all.collect()
}

fn left(own: &Changed) -> Vec<&str> {
    let all = own.verdict.doubts().iter().filter_map(|own| match own {
        Doubt::LeftBehind { handles, .. } => Some(handles),
        _ => None,
    });
    all.flatten().map(String::as_str).collect()
}

#[test]
fn a_clean_edit_is_direct() {
    for desk in desks() {
        let own = desk.run(json!([line()]), &["36", "~9", "FFFF"]);
        assert_eq!(own.verdict, Verdict::Direct, "{}", own.text());
        assert!(own.bytes.is_some() && own.handle_map.contains_key("~1"));
        assert!(
            own.text()
                .starts_with("verdict: direct\napplied 1 of 1 ops\n")
        );
        let none = desk.run(json!([]), &["36"]);
        assert_eq!(none.verdict, Verdict::Direct);
        assert_eq!(none.bytes.as_ref(), Some(&desk.bytes));
    }
}

#[test]
fn a_dropped_op_gives_reasons_and_no_file() {
    for desk in desks() {
        let own = desk.run(json!([line(), step("delete", &["FFFF"], json!({}))]), &[]);
        let [Doubt::Dropped(lost)] = own.verdict.doubts() else {
            panic!("{}", own.text());
        };
        assert_eq!((lost.op.as_str(), lost.target.as_str()), ("delete", "FFFF"));
        assert!(own.bytes.is_none() && own.handle_map.is_empty());
        assert_eq!((own.applied, own.diff.added), (1, 1));
        let text = own.text();
        assert!(
            text.starts_with("verdict: draft, and no new file, because\n* op \"delete\" on \"FFFF\" was dropped: ")
                && text.contains("\n1 of 2 ops can be applied; tried without saving, they give:\n1 added"),
            "{text}"
        );
        let plain = ops(json!([line(), step("delete", &["FFFF"], json!({}))]));
        let plain = arc::sheet_edit(&desk.bytes, desk.kind, Some("Model"), &plain).unwrap();
        assert!(plain.applied == 1 && plain.bytes != desk.bytes);
    }
}

#[test]
fn a_dropped_op_leaves_every_file_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
    for desk in desks() {
        let (old, new, edit) = (
            at(&format!("old.{}", desk.kind)),
            at(&format!("new.{}", desk.kind)),
            at("ops.json"),
        );
        std::fs::write(&old, &desk.bytes).unwrap();
        std::fs::write(&new, "kept").unwrap();
        let all = json!({"view": "Model", "ops": [line(), step("delete", &["FFFF"], json!({}))]});
        std::fs::write(&edit, all.to_string()).unwrap();
        let (code, out, told) = arc(&["render", &old, "--change", &edit, "-o", &new]);
        assert!(code == 2 && out.is_empty(), "{code} {out}");
        assert!(
            told.contains("fix this op or leave it out")
                && told.ends_with(
                    "nothing was written\n    fix: repair each line marked * and run it again\n"
                ),
            "{told}"
        );
        assert_eq!(std::fs::read(&old).unwrap(), desk.bytes);
        assert_eq!(std::fs::read(&new).unwrap(), b"kept");

        let all = json!({"view": "Model", "ops": [line()]});
        std::fs::write(&edit, all.to_string()).unwrap();
        let (code, tried, _) = arc(&["verify", &old, &edit]);
        assert!(
            code == 0 && tried.starts_with("verdict: direct\n"),
            "{tried}"
        );

        let all = json!({"view": "Model", "busy": ["37"], "ops": [down(&["37"])]});
        std::fs::write(&edit, all.to_string()).unwrap();
        let (code, tried, _) = arc(&["verify", &old, &edit]);
        assert!(
            code == 1 && tried.starts_with("verdict: draft, because\n"),
            "{tried}"
        );
        let (code, wrote, _) = arc(&["render", &old, "--change", &edit, "-o", &new]);
        assert_eq!(code, 0);
        assert!(wrote.contains("* the person is working on 37; "), "{wrote}");
        assert_ne!(std::fs::read(&new).unwrap(), b"kept");
    }
}

#[test]
fn a_size_left_behind_makes_a_draft_until_it_follows() {
    for desk in desks() {
        let size = desk.size("k6");
        let face = "37";
        let own = desk.run(json!([down(&[face])]), &[]);
        assert!(!left(&own).contains(&size), "{}", own.text());
        let end = [face, "39", "3A", "3B", "3C"];
        let own = desk.run(json!([down(&end)]), &[]);
        assert_eq!(left(&own), own.diff.left);
        assert!(left(&own).contains(&size) && own.bytes.is_some());
        assert!(own.text().contains(" did not follow: "), "{}", own.text());

        let Mark::Line([x, low, _, high]) = desk
            .sheet
            .items
            .iter()
            .find(|own| own.look.handle == face)
            .unwrap()
            .mark
        else {
            panic!("the end face is a line");
        };
        let reshape = json!({"cmd": "geometry", "items": [{"t": "D", "dm": "linear", "layer": "DIM",
            "p": [x, low.min(high) - 3.0, x, low.max(high) - 3.0], "at": [x - 22.0, low]}]});
        let own = desk.run(json!([down(&end), step("replace", &[size], reshape)]), &[]);
        assert_eq!(own.verdict, Verdict::Direct, "{}", own.text());
    }
}

#[test]
fn what_the_person_works_on_makes_a_draft() {
    for desk in desks() {
        let group = desk.sheet.bundles[0][0].as_str();
        let lock = json!({"action": "lock", "name": "OUTLINE"});
        for (all, busy) in [
            (json!([down(&["37"])]), "37"),
            (json!([step("delete", &["4b"], json!({}))]), "4b"),
            (
                json!([step("group", &[group], json!({"action": "split"}))]),
                group,
            ),
            (json!([step("layer", &[], lock)]), "37"),
        ] {
            let own = desk.run(all.clone(), &[busy, "36FFF"]);
            let want = Doubt::Busy {
                handles: vec![busy.to_uppercase()],
            };
            assert!(own.verdict.doubts().contains(&want), "{}", own.text());
            assert!(own.bytes.is_some());
            let other = desk.size("H7");
            let own = desk.run(all, &[other]);
            let busy = |own: &Doubt| matches!(own, Doubt::Busy { .. });
            assert!(!own.verdict.doubts().iter().any(busy), "{}", own.text());
        }
    }
}

#[test]
fn a_failed_check_makes_a_draft() {
    for desk in desks() {
        let size = desk.size("k6");
        let adrift = json!({"cmd": "geometry", "items": [{"t": "D", "dm": "linear",
            "layer": "DIM", "p": [1, 1, 1, 36], "at": [-20, 20]}]});
        let own = desk.run(json!([step("replace", &[size], adrift)]), &[]);
        assert_eq!(failed(&own), [SheetCheck::SizeEnds], "{}", own.text());

        let own = desk.run(json!([down(&["4C"])]), &[]);
        assert_eq!(failed(&own), [SheetCheck::HatchEdge], "{}", own.text());
        let hatch = own.verdict.doubts().iter().find_map(|own| match own {
            Doubt::Failed { handle, .. } => handle.clone(),
            _ => None,
        });
        let hatch = hatch.unwrap();
        let own = desk.run(json!([down(&["4C", "4E", &hatch])]), &[]);
        assert!(failed(&own).is_empty(), "{}", own.text());

        let round = json!({"id": "a", "kind": "create", "params": {"cmd": "arc",
            "new_handles": ["~1"], "items": [{"t": "A", "layer": "OUTLINE", "p": [0, 0], "r": 7, "a": [0, 90]}]}});
        let note = json!({"id": "b", "kind": "create", "params": {"cmd": "text",
            "new_handles": ["~2"], "items": [{"t": "T", "layer": "TEXT", "p": [9, 9], "s": "R7", "ht": 5}]}});
        let first = desk.run(json!([round, note]), &[]);
        assert_eq!(first.verdict, Verdict::Direct, "{}", first.text());
        let grow = step(
            "scale",
            &[&first.handle_map["~1"]],
            json!({"factor": 2, "cx": 0, "cy": 0}),
        );
        let next = arc::sheet_change(
            &first.bytes.unwrap(),
            desk.kind,
            Some("Model"),
            &ops(json!([grow])),
            arc::Limits::default(),
            arc::Look::Skip,
        )
        .unwrap();
        assert_eq!(failed(&next), [SheetCheck::RadiusText], "{}", next.text());

        let own = desk.run(json!([step("delete", &[&hatch], json!({}))]), &[]);
        assert!(failed(&own).is_empty(), "{}", own.text());
        assert!(own.bytes.is_some());
    }
}

#[test]
fn a_look_change_on_a_hatch_edge_is_direct_and_a_shape_change_is_a_draft() {
    for desk in desks() {
        let looks = [
            json!({"color": 1}),
            json!({"lineweight": 35}),
            json!({"linetype": "HIDDEN"}),
            json!({"color": 1, "lineweight": 35, "linetype": "HIDDEN"}),
        ];
        for look in looks {
            let own = desk.run(json!([step("set_props", &["4C"], look)]), &[]);
            assert_eq!(own.verdict, Verdict::Direct, "{}", own.text());
            assert!(!own.text().contains("fills the outline"), "{}", own.text());
            assert_ne!(own.bytes.as_deref(), Some(&desk.bytes[..]));
        }

        let red = step("set_props", &["4C"], json!({"color": 1}));
        let turn = step("rotate", &["4C"], json!({"angle": 5, "cx": 0, "cy": 0}));
        for shape in [
            json!([down(&["4C"])]),
            json!([turn]),
            json!([red, down(&["4C"])]),
            json!([step("delete", &["4C"], json!({}))]),
        ] {
            let own = desk.run(shape, &[]);
            assert_eq!(failed(&own), [SheetCheck::HatchEdge], "{}", own.text());
        }
    }
}

fn flange() -> Vec<u8> {
    let mut doc = CadDocument::new();
    let mut put = |own: EntityType| doc.add_entity(own).unwrap();
    let line = |a: [f64; 2], b: [f64; 2]| {
        EntityType::Line(Line::from_points(
            Vector3::new(a[0], a[1], 0.0),
            Vector3::new(b[0], b[1], 0.0),
        ))
    };
    put(line([0.0, 0.0], [100.0, 0.0]));
    put(line([100.0, 0.0], [100.0, 60.0]));
    put(line([100.0, 60.0], [0.0, 60.0]));
    put(line([0.0, 60.0], [0.0, 0.0]));
    put(EntityType::Circle(Circle::from_center_radius(
        Vector3::new(30.0, 30.0, 0.0),
        5.0,
    )));
    DxfWriter::new(&doc).write_to_vec().unwrap()
}

fn tried(bytes: &[u8], all: Value) -> Changed {
    arc::sheet_change(
        bytes,
        "dxf",
        Some("Model"),
        &ops(all),
        arc::Limits::default(),
        arc::Look::Skip,
    )
    .unwrap()
}

fn plate() -> (Vec<u8>, impl Fn(&str) -> String) {
    let size = |id: &str, p: [f64; 4], at: [f64; 2]| {
        json!({"id": id, "kind": "create", "params": {"cmd": "dim",
        "new_handles": [format!("~{id}")], "items": [{"t": "D", "layer": "0", "dm": "linear", "p": p, "at": at}]}})
    };
    let first = tried(
        &flange(),
        json!([
            size("width", [0.0, 60.0, 100.0, 60.0], [50.0, 75.0]),
            size("hole", [25.0, 30.0, 0.0, 60.0], [-15.0, 40.0]),
            {"id": "note", "kind": "create", "params": {"cmd": "text", "new_handles": ["~note"],
                "items": [{"t": "M", "layer": "0", "p": [50, 45], "s": "Ø10", "ht": 3.5, "j": 1}]}},
            {"id": "lead", "kind": "create", "params": {"cmd": "leader", "new_handles": ["~lead"],
                "items": [{"t": "G", "layer": "0", "p": [33, 34, 45, 43, 49, 43], "note": "~note"}]}},
        ]),
    );
    assert_eq!(first.applied, 4, "{}", first.text());
    let names = first.handle_map.clone();
    (first.bytes.unwrap(), move |own: &str| {
        names[&format!("~{own}")].clone()
    })
}

fn drawn(bytes: &[u8], wanted: impl Fn(&Mark) -> bool) -> String {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("plate.dxf");
    std::fs::write(&file, bytes).unwrap();
    let sheet = read(&file, Some("Model"));
    let found = sheet.items.into_iter().find(|own| wanted(&own.mark));
    found.unwrap().look.handle
}

#[test]
fn a_size_that_still_measures_its_edge_is_not_left_behind() {
    let (bytes, name) = plate();
    let right = drawn(
        &bytes,
        |own| matches!(own, Mark::Line([a, _, b, _]) if a.min(*b) > 99.0),
    );
    let top = drawn(
        &bytes,
        |own| matches!(own, Mark::Line([_, a, _, b]) if a.min(*b) > 59.0),
    );
    let cut = json!({"id": "cut", "kind": "replace", "handles": [right, top], "params": {"cmd": "chamfer",
        "ax": 100, "ay": 10, "bx": 10, "by": 60, "d1": 10, "d2": 10, "new_handles": ["~c"]}});
    let own = tried(&bytes, json!([cut]));
    assert_eq!(own.verdict, Verdict::Direct, "{}", own.text());

    let own = tried(
        &bytes,
        json!([step("move", &[&right], json!({"dx": 5, "dy": 0}))]),
    );
    assert_eq!(left(&own), [name("width")], "{}", own.text());
}

#[test]
fn a_bigger_hole_tells_the_op_that_makes_its_leader_follow() {
    let (bytes, name) = plate();
    let hole = drawn(&bytes, |own| matches!(own, Mark::Circle { .. }));
    let grow = step(
        "scale",
        &[&hole],
        json!({"factor": 1.2, "cx": 30, "cy": 30}),
    );
    let own = tried(&bytes, json!([grow]));
    assert_eq!(left(&own), [name("lead")], "{}", own.text());
    let mend = own.verdict.doubts().iter().find_map(|own| match own {
        Doubt::LeftBehind { mends, .. } => mends.first().cloned(),
        _ => None,
    });
    let mend = mend.unwrap();
    assert!(own.text().contains(&mend), "{}", own.text());
    let mut mend: Value = serde_json::from_str(&mend).unwrap();
    mend["id"] = json!("mend");
    let words = step(
        "replace",
        &[&name("lead")],
        json!({"cmd": "set_note", "text": "Ø12"}),
    );
    let own = tried(&bytes, json!([grow, mend, words]));
    assert_eq!(own.verdict, Verdict::Direct, "{}", own.text());
    let text = own.bytes.unwrap();
    drawn(
        &text,
        |own| matches!(own, Mark::Text(own) if own.text == "Ø12"),
    );
}

#[test]
fn a_size_whose_part_is_removed_is_left_for_the_person() {
    let (bytes, name) = plate();
    let hole = drawn(&bytes, |own| matches!(own, Mark::Circle { .. }));
    let own = tried(&bytes, json!([step("delete", &[&hole], json!({}))]));
    let gone = left(&own);
    assert!(gone.contains(&name("lead").as_str()), "{}", own.text());
    let want = format!("leave {} as it is and tell them", gone.join(" "));
    assert!(own.text().contains(&want), "{}", own.text());
    assert!(!own.text().contains("add these ops"), "{}", own.text());
}

#[test]
fn a_moved_edge_tells_the_size_where_to_go() {
    let (bytes, name) = plate();
    let right = drawn(
        &bytes,
        |own| matches!(own, Mark::Line([a, _, b, _]) if a.min(*b) > 99.0),
    );
    let top = drawn(
        &bytes,
        |own| matches!(own, Mark::Line([_, a, _, b]) if a.min(*b) > 59.0),
    );
    let grown =
        json!({"cmd": "geometry", "items": [{"t": "L", "layer": "0", "p": [105, 60, 0, 60]}]});
    let all = [
        step("move", &[&right], json!({"dx": 5, "dy": 0})),
        step("replace", &[&top], grown),
    ];
    let own = tried(&bytes, json!(all));
    assert_eq!(left(&own), [name("width")], "{}", own.text());
    let want = format!(
        r#"{{"handles":["{}"],"kind":"replace","params":{{"cmd":"set_dim","to":[105.0,60.0]}}}}"#,
        name("width")
    );
    assert!(own.text().contains(&want), "{}", own.text());
}

#[test]
fn a_made_up_field_is_refused_by_name() {
    let own = json!({"id": "1", "kind": "replace", "handles": ["2A"], "params": {"cmd": "set_dim", "p1": [1, 2]}});
    let said = serde_json::from_value::<arc_geom::sheet::ops::SheetOp>(own).unwrap_err();
    let said = said.to_string();
    assert!(
        said.contains("unknown field `p1`") && said.contains("`from`"),
        "{said}"
    );
}

#[test]
fn an_edit_that_leaves_the_marked_area_waits_for_the_person() {
    let desk = desks().next().unwrap();
    let hole = desk.item(|own| matches!(own.mark, Mark::Circle { .. }));
    let Mark::Circle { centre, radius } = desk
        .sheet
        .items
        .iter()
        .find(|own| own.look.handle == hole)
        .unwrap()
        .mark
        .clone()
    else {
        panic!()
    };
    let [x, y] = centre;
    let around = |by: f64| [x - by, y - by, x + by, y + by];
    let wider = |area| {
        arc::sheet_change(
            &desk.bytes,
            desk.kind,
            Some("Model"),
            &ops(json!([step(
                "scale",
                &[hole],
                json!({"factor": 1.5, "cx": x, "cy": y})
            )])),
            arc::Limits {
                busy: &[],
                area: Some(arc::Area {
                    view: "Model",
                    corners: area,
                }),
            },
            arc::Look::Skip,
        )
        .unwrap()
    };
    let outside = |own: &Changed| {
        let all = own.verdict.doubts().iter();
        all.filter_map(|own| match own {
            Doubt::Outside { handles } => Some(handles.clone()),
            _ => None,
        })
        .next()
    };
    let tight = wider(around(radius * 1.1));
    assert!(outside(&tight).unwrap().contains(&hole.to_owned()));
    assert!(tight.bytes.is_some(), "the draft is kept: {}", tight.text());
    assert!(
        !outside(&wider(around(radius * 1.6))).is_some_and(|own| own.contains(&hole.to_owned()))
    );
}
