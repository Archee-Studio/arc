use arc_design::{CAD_HINTS, Design, Library, Value, bodies, design};

use super::{CAD_SHEET_KEYS, effective_sheet_node, merge_sheet_cad, sheet_hint, wrapper_chain};
use crate::paper::Item;
use crate::sheet::{compose, gaps, numbered, shafts};
use crate::standard::{Margins, StandardId, resolve};
use crate::tongue::Tongue;

fn load(src: &str) -> (Design, Vec<arc_solid::Body>) {
    let lib = Library::load("test", &|_| Some(src.to_owned()))
        .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    let found = design(&lib, None)
        .unwrap_or_else(|errs| panic!("design failed: {errs:?}"))
        .0;
    let built = bodies(&found.root).unwrap_or_else(|e| panic!("bodies failed: {e:?}"));
    (found, built)
}

fn collect_words(items: &[Item], out: &mut Vec<String>) {
    for item in items {
        match item {
            Item::Words(words) => out.push(words.text.clone()),
            Item::Sign(sign) => {
                collect_words(&sign.parts, out);
                for tag in &sign.tags {
                    out.push(tag.words.text.clone());
                }
                for slot in sign.grid.iter().flat_map(|grid| &grid.slots) {
                    out.push(slot.text.clone());
                }
            }
            _ => {}
        }
    }
}

fn sheet_words(sheet: &crate::paper::Sheet) -> Vec<String> {
    let mut out = Vec::new();
    collect_words(&sheet.items, &mut out);
    collect_words(&sheet.frame, &mut out);
    out
}

const REDUCER_SRC: &str = r#"arc 0.1.0

part housing_part {
  body = block { length = 160 mm, width = 120 mm, height = 120 mm }
  room = block { length = 120 mm, width = 80 mm, height = 80 mm, cut = true }
  join room in body.top { centred = true, lift = -20 mm }
}

part shaft_part {
  in speed = 1000 rpm
  in torque = 50 Nm
  body = cylinder { d = 30 mm, length = 180 mm }
}

part reducer {
  in power = 5 kW
  in speed = 1000 rpm
  torque = power / speed * 1 rad
  cad = {
    language = "vi",
    standard = "TCVN",
    general = "TCVN 5712-1",
    roughness = "Ra 6.3",
    sheet = "A0",
    scale = 0.2,
    views = ["section", "section_front", "left"],
    title = { project = "Hop giam toc", name = "Hop giam toc truc vit", number = "HGT-00" },
    notes = ["Kiem tra do kin dau"],
    medium = [{ of = "housing.room", kind = "oil", mode = "bath", high = -40 mm, low = -60 mm }],
    shafts = [{ speed = 1000 rpm, torque = 47.7 Nm }, { speed = 250 rpm, torque = 180 Nm }]
  }
  housing = housing_part {}
  input = shaft_part { speed = 1000 rpm, torque = 47.7 Nm }
  output = shaft_part { speed = 250 rpm, torque = 180 Nm }
  join input in housing.room { centred = true }
  join output on input.body.end
}
"#;

#[test]
fn sheet_keys_are_all_registered_cad_hints() {
    for key in CAD_SHEET_KEYS {
        assert!(
            CAD_HINTS.iter().any(|spec| spec.name == key),
            "unknown sheet key `{key}` not in CAD_HINTS"
        );
    }
}

fn assert_vi_tcvn_words(words: &[String], notes: &[crate::sheet::Note]) {
    for (needle, label) in [
        ("HGT-00", "title number"),
        ("TCVN 5712-1", "general tolerance"),
        ("Kiem tra do kin dau", "note"),
        ("Đặc tính kỹ thuật", "Vietnamese shafts table header"),
        ("dầu", "Vietnamese oil level label"),
    ] {
        assert!(
            words
                .iter()
                .any(|w| w.to_lowercase().contains(&needle.to_lowercase())),
            "missing {label} (`{needle}`) in {words:?}"
        );
    }
    assert!(
        words.iter().any(|w| w.contains("Hop giam toc"))
            && words.iter().any(|w| w.contains("truc vit")),
        "missing title name in {words:?}"
    );
    assert!(
        !notes.iter().any(|n| n.0.contains("there is no view")),
        "unexpected view error: {notes:?}"
    );
    assert!(
        !notes
            .iter()
            .any(|n| n.0.contains("cad.medium asks for `housing.room`")),
        "unprefixed medium path failed: {notes:?}"
    );
    assert!(
        words.iter().any(|w| matches!(w.as_str(), "A-A" | "B-B")),
        "expected section views from inherited cad.views, got words={words:?}"
    );
}

#[test]
fn thin_wrapper_inherits_all_sheet_cad_hints_and_renders_vi_tcvn_all_views() {
    let src = format!("{REDUCER_SRC}\npart drive {{\n  reducer = reducer {{}}\n}}\n");
    let (found, built) = load(&src);
    let wrapped = effective_sheet_node(&found.root).expect("unwrapped reducer");
    assert_eq!(wrapped.name, "reducer");

    for (key, expected) in [
        ("language", "vi"),
        ("standard", "TCVN"),
        ("general", "TCVN 5712-1"),
        ("roughness", "Ra 6.3"),
        ("sheet", "A0"),
    ] {
        assert_eq!(
            sheet_hint(&found.root, key).and_then(Value::text),
            Some(expected),
            "key={key}"
        );
    }
    assert_eq!(resolve(&found.root).standard, StandardId::Tcvn);
    assert_eq!(shafts(&found.root).len(), 2);

    let (sheet, notes) = compose(&found, &built, &Vec::new);
    assert_eq!(sheet.name, "A0", "notes={notes:?}");
    assert!((sheet.scale - 0.2).abs() < 1e-6, "scale={}", sheet.scale);
    assert_eq!(
        sheet.look.margins,
        Margins {
            left: 20.0,
            top: 5.0,
            right: 5.0,
            bottom: 5.0,
        }
    );
    assert_vi_tcvn_words(&sheet_words(&sheet), &notes);

    let owed = gaps(&found, &built);
    for forbidden in [
        "oil level",
        "general tolerance",
        "roughness",
        "no drawing number",
    ] {
        assert!(
            !owed.iter().any(|g| g.what.contains(forbidden)),
            "unexpected `{forbidden}` gap: {owed:?}"
        );
    }

    let mut part = found.part("reducer.input").expect("input part");
    numbered(&found, &mut part, || Some(3));
    assert_eq!(
        part.root
            .hint("cad", "title")
            .and_then(|t| t.field("number"))
            .and_then(Value::text),
        Some("HGT-03")
    );
}

#[test]
fn wrapper_with_calc_only_sibling_still_inherits_from_sole_geometry_child() {
    let src = format!(
        "{REDUCER_SRC}\npart calc_plan {{\n  in power = 5 kW\n  in ratio = 4\n  factor = ratio * 2\n}}\npart drive {{\n  sizes = calc_plan {{}}\n  reducer = reducer {{}}\n}}\n"
    );
    let (found, built) = load(&src);
    assert_eq!(
        effective_sheet_node(&found.root).map(|node| node.name.as_str()),
        Some("reducer")
    );
    assert_eq!(
        sheet_hint(&found.root, "language").and_then(Value::text),
        Some("vi")
    );
    assert_eq!(
        sheet_hint(&found.root, "standard").and_then(Value::text),
        Some("TCVN")
    );
    let (sheet, _) = compose(&found, &built, &Vec::new);
    assert_eq!(sheet.name, "A0");
    let words = sheet_words(&sheet);
    assert!(words.iter().any(|w| w.contains("Đặc tính kỹ thuật")));
}

#[test]
fn explicit_root_cad_keys_override_wrapped_child_per_key() {
    let src = format!(
        "{REDUCER_SRC}\npart drive {{\n  cad = {{ language = \"en\", sheet = \"A1\", scale = 0.25, medium = false }}\n  reducer = reducer {{}}\n}}\n"
    );
    let (found, built) = load(&src);
    let merged = merge_sheet_cad(&found.root).expect("merged cad");
    assert_eq!(merged.field("language").and_then(Value::text), Some("en"));
    assert_eq!(merged.field("sheet").and_then(Value::text), Some("A1"));
    assert_eq!(merged.field("standard").and_then(Value::text), Some("TCVN"));
    assert_eq!(
        merged.field("general").and_then(Value::text),
        Some("TCVN 5712-1")
    );
    assert_eq!(merged.field("medium").and_then(Value::flag), Some(false));
    assert!(merged.field("oil").is_none());

    let (sheet, _) = compose(&found, &built, &Vec::new);
    assert_eq!(sheet.name, "A1");
    assert!((sheet.scale - 0.25).abs() < 1e-6);
    let words = sheet_words(&sheet);
    assert!(
        words.iter().any(|w| w.contains("Technical data")),
        "expected English header when root overrides language=en, got {words:?}"
    );
    assert!(
        !words.iter().any(|w| w.contains("Đặc tính kỹ thuật")),
        "child language=vi leaked over root language=en"
    );
}

#[test]
fn nested_thin_wrappers_inherit_nearest_first_and_prefix_paths() {
    let src = r#"arc 0.1.0

part inner {
  cad = {
    language = "vi",
    standard = "TCVN",
    sheet = "A0",
    medium = [{ of = "room", kind = "oil", mode = "bath", high = -20 mm, low = -30 mm }],
    open = [{ of = "bore", view = "front", exclude = ["lid"], slice = ["pin"] }],
    details = [{ of = "pin", view = "front", r = 10 mm, scale = 2 }],
    aux = "lid.top",
    sheets = [{ of = "pin", general = "TCVN 5712-1" }],
    dims = [{ from = "pin", to = "lid", view = "front" }, { hide = "across" }]
  }
  body = block { length = 80 mm, width = 80 mm, height = 80 mm }
  room = block { length = 50 mm, width = 50 mm, height = 50 mm, cut = true }
  bore = cylinder { d = 20 mm, length = 30 mm, cut = true }
  lid = block { length = 20 mm, width = 20 mm, height = 10 mm }
  pin = cylinder { d = 10 mm, length = 30 mm }
  join room in body.top { centred = true, lift = -15 mm }
  join bore in body.top { centred = true }
  join lid on body.top
  join pin on lid.top
}

part middle {
  cad = { sheet = "A1" }
  inner = inner {}
}

part outer {
  middle = middle {}
}
"#;
    let (found, _) = load(src);
    let names: Vec<&str> = wrapper_chain(&found.root)
        .into_iter()
        .map(|node| node.name.as_str())
        .collect();
    assert_eq!(names, vec!["middle", "inner"]);
    assert_eq!(
        sheet_hint(&found.root, "sheet").and_then(Value::text),
        Some("A1")
    );
    assert_eq!(
        sheet_hint(&found.root, "language").and_then(Value::text),
        Some("vi")
    );

    let merged = merge_sheet_cad(&found.root).expect("merged cad");
    let medium_of = merged
        .field("medium")
        .and_then(|v| match v {
            Value::List(items) => items.first(),
            _ => None,
        })
        .and_then(|v| v.field("of"))
        .and_then(Value::text);
    assert_eq!(medium_of, Some("middle.inner.room"));

    let open = merged
        .field("open")
        .and_then(|v| match v {
            Value::List(items) => items.first(),
            _ => None,
        })
        .expect("open entry");
    assert_eq!(
        open.field("of").and_then(Value::text),
        Some("middle.inner.bore")
    );
    assert_eq!(
        open.field("exclude")
            .and_then(|v| match v {
                Value::List(items) => items.first(),
                _ => None,
            })
            .and_then(Value::text),
        Some("middle.inner.lid")
    );
    assert_eq!(
        open.field("slice")
            .and_then(|v| match v {
                Value::List(items) => items.first(),
                _ => None,
            })
            .and_then(Value::text),
        Some("middle.inner.pin")
    );

    let details_of = merged
        .field("details")
        .and_then(|v| match v {
            Value::List(items) => items.first(),
            _ => None,
        })
        .and_then(|v| v.field("of"))
        .and_then(Value::text);
    assert_eq!(details_of, Some("middle.inner.pin"));

    assert_eq!(
        merged.field("aux").and_then(Value::text),
        Some("middle.inner.lid.top")
    );

    let sheets_of = merged
        .field("sheets")
        .and_then(|v| match v {
            Value::List(items) => items.first(),
            _ => None,
        })
        .and_then(|v| v.field("of"))
        .and_then(Value::text);
    assert_eq!(sheets_of, Some("middle.inner.pin"));

    let dims = match merged.field("dims") {
        Some(Value::List(items)) => items,
        other => panic!("expected dims list, got {other:?}"),
    };
    assert_eq!(
        dims[0].field("from").and_then(Value::text),
        Some("middle.inner.pin")
    );
    assert_eq!(
        dims[0].field("to").and_then(Value::text),
        Some("middle.inner.lid")
    );
    assert_eq!(dims[1].field("hide").and_then(Value::text), Some("across"));
}

#[test]
fn multi_body_assembly_does_not_hijack_sibling_sheet_cad() {
    let src = r#"arc 0.1.0

part left_part {
  cad = {
    language = "vi",
    standard = "TCVN",
    sheet = "A0",
    views = ["section"],
    title = { name = "Left Only", number = "L-01" },
    shafts = [{ speed = 1000 rpm, torque = 10 Nm }, { speed = 500 rpm, torque = 20 Nm }]
  }
  body = block { length = 40 mm, width = 30 mm, height = 20 mm }
}

part right_part {
  body = block { length = 40 mm, width = 30 mm, height = 20 mm }
}

part asm {
  left = left_part {}
  right = right_part {}
  join right on left.body.end
}
"#;
    let (found, built) = load(src);
    assert!(effective_sheet_node(&found.root).is_none());
    assert!(merge_sheet_cad(&found.root).is_none());
    assert!(sheet_hint(&found.root, "language").is_none());
    assert!(sheet_hint(&found.root, "standard").is_none());
    assert!(sheet_hint(&found.root, "views").is_none());
    assert!(sheet_hint(&found.root, "title").is_none());
    assert!(sheet_hint(&found.root, "shafts").is_none());
    assert_eq!(resolve(&found.root).standard, StandardId::Iso);
    assert!(!Tongue::of(&found.root).foreign());
    assert!(shafts(&found.root).is_empty());

    let (sheet, _) = compose(&found, &built, &Vec::new);
    let words = sheet_words(&sheet);
    assert!(
        !words.iter().any(|w| w.contains("Left Only")),
        "sibling title leaked onto assembly: {words:?}"
    );
}

#[test]
fn primitive_solid_child_is_not_unwrapped_and_per_part_hints_stay_local() {
    let prim_src = r#"arc 0.1.0
part plate {
  body = block { length = 40 mm, width = 20 mm, height = 5 mm, cad = { dims = false, hatch = false, kind = "turned" } }
}
"#;
    let (found, _) = load(prim_src);
    assert!(effective_sheet_node(&found.root).is_none());
    assert!(sheet_hint(&found.root, "dims").is_none());
    assert!(sheet_hint(&found.root, "hatch").is_none());
    assert!(sheet_hint(&found.root, "kind").is_none());

    let wrap_src = r#"arc 0.1.0
part inner {
  cad = {
    language = "vi",
    hatch = false,
    kind = "turned",
    whole = true,
    marks = [{ datum = "A", face = "body.top" }]
  }
  body = block { length = 40 mm, width = 20 mm, height = 5 mm }
}
part outer {
  inner = inner {}
}
"#;
    let (found, _) = load(wrap_src);
    assert_eq!(
        effective_sheet_node(&found.root).map(|n| n.name.as_str()),
        Some("inner")
    );
    let merged = merge_sheet_cad(&found.root).expect("merged cad");
    assert_eq!(merged.field("language").and_then(Value::text), Some("vi"));
    assert!(merged.field("hatch").is_none());
    assert!(merged.field("kind").is_none());
    assert!(merged.field("whole").is_none());
    assert!(merged.field("marks").is_none());
}

#[test]
fn oil_hint_on_wrapper_child_is_not_double_warned_and_root_medium_suppresses_it() {
    let src = r#"arc 0.1.0
part inner {
  cad = {
    oil = { of = "room", high = -20 mm, low = -30 mm }
  }
  body = block { length = 80 mm, width = 80 mm, height = 80 mm }
  room = block { length = 50 mm, width = 50 mm, height = 50 mm, cut = true }
  join room in body.top { centred = true, lift = -15 mm }
}
part outer {
  inner = inner {}
}
"#;
    let (found, built) = load(src);
    let (_, notes) = compose(&found, &built, &Vec::new);
    let oil_warnings = notes
        .iter()
        .filter(|n| n.0.contains("cad.oil is deprecated"))
        .count();
    assert_eq!(
        oil_warnings, 1,
        "expected 1 oil deprecation note, got {notes:?}"
    );

    let blocked = src.replace(
        "part outer {\n  inner = inner {}\n}",
        "part outer {\n  cad = { medium = false }\n  inner = inner {}\n}",
    );
    let (found, _) = load(&blocked);
    let merged = merge_sheet_cad(&found.root);
    assert!(
        merged.is_none(),
        "expected no inherited oil when root sets medium=false, got {merged:?}"
    );
}
