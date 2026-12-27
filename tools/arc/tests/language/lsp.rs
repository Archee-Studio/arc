use crate::talk;

use arc::{ENGINES, Form, Record, host};
use serde_json::{Value as Json, json};
use talk::Talk;

const POST: &str = "arc 0.1.0

use ./foot
use std/key

part post {
  in height = 120 mm

  stem = cylinder { d = 40 mm, length = height }
  base = foot { d = stem.d + 20 mm }
  groove = keyway { d = stem.d, length = 20 mm }
  join stem on base.end
  join groove in stem.side { at = 10 mm }
  cad = { details = { of = \"stem\", scale = 2 } }
}
";
const FOOT: &str = "arc 0.1.0

part foot {
  about = \"a round plate\"
  in d: length
  plate = cylinder { d = d, length = 10 mm }
}
";

fn messages(found: &[Json]) -> Vec<&str> {
    let shown = found.iter().map(|fault| fault["message"].as_str().unwrap());
    shown.collect()
}

fn labels(found: &Json) -> Vec<&str> {
    let items = found.as_array().unwrap().iter();
    items.map(|item| item["label"].as_str().unwrap()).collect()
}

#[test]
fn an_error_is_told_as_verify_tells_it_and_goes_when_fixed() {
    let mut talk = Talk::new(&[("foot.arcl", FOOT)]);
    let bad = POST.replace("d = stem.d + 20 mm", "dd = stem.d + 20 mm");
    talk.open("post.arcl", &bad);
    let found = talk.faults("post.arcl");
    let files = [("post.arcl", bad.as_str()), ("foot.arcl", FOOT)];
    let files = files.map(|(name, text)| (name.to_owned(), text.to_owned()));
    let record = Record::new(files.into_iter().collect());
    let told = record.design("post.arcl", None).unwrap_err();
    let told: Vec<String> = told
        .iter()
        .map(|report| format!("{}\nfix: {}", report.message, report.fix))
        .collect();
    assert_eq!(messages(&found), told);
    talk.edit("post.arcl", "dd = stem.d", "d = stem.d");
    assert_eq!(talk.faults("post.arcl"), Vec::<Json>::new());
}

#[test]
fn a_broken_line_does_not_silence_the_others() {
    let mut talk = Talk::new(&[("foot.arcl", FOOT)]);
    let bad = POST
        .replace(
            "  in height = 120 mm\n",
            "  in height = 120 mm\n  wide = \n",
        )
        .replace("stem.d, length", "stem.dd, length")
        .replace("join groove in stem.side", "join groove in stem.sid");
    talk.open(
        "post.arcl",
        &format!("{bad}\npart spare {{\n  a = nothing + 1\n}}\n"),
    );
    let found = talk.faults("post.arcl");
    let lines: Vec<u64> = found
        .iter()
        .map(|fault| fault["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, [7, 11, 13, 18], "{:?}", messages(&found));
}

#[test]
fn hover_gives_the_value_and_what_a_part_takes() {
    let mut talk = Talk::new(&[("foot.arcl", FOOT)]);
    let text = POST.replace("120 mm\n", "120 mm assumed \"a guess\"\n");
    talk.open("post.arcl", &text);
    for (needle, holds) in [
        ("assumed \"", "an assumption"),
        ("height }", "assumed \"a guess\""),
        ("d = stem.d + 20", "= `60 mm`"),
        ("height }", "= `120 mm`"),
        ("foot {", "a round plate"),
        ("keyway {", "the key slot in a shaft"),
        ("cylinder {", "faces: start, end, side"),
        ("20 mm }\n  groove", "length"),
        ("details", "a spot enlarged"),
    ] {
        let text = talk.hover("post.arcl", needle);
        assert!(text.contains(holds), "{needle}: {text}");
    }
}

#[test]
fn a_jump_lands_in_the_library_and_in_other_files() {
    let mut talk = Talk::new(&[("foot.arcl", FOOT)]);
    talk.open("post.arcl", POST);
    for (needle, name, line) in [
        ("keyway {", "std/key.arcl", "part keyway {"),
        ("foot {", "foot.arcl", "part foot {"),
        ("d = stem.d + 20", "foot.arcl", "  in d: length"),
        ("stem\"", "post.arcl", "  stem = cylinder"),
    ] {
        let found = talk.ask("textDocument/definition", "post.arcl", needle, json!({}));
        let uri = found["uri"].as_str().unwrap();
        assert!(uri.ends_with(name), "{needle}: {uri}");
        let place = uri.strip_prefix("file://").unwrap().replace("%3A", ":");
        let place = if cfg!(windows) { &place[1..] } else { &place };
        let text = std::fs::read_to_string(place).unwrap_or_else(|_| POST.to_owned());
        let at = usize::try_from(found["range"]["start"]["line"].as_u64().unwrap()).unwrap();
        assert!(text.lines().nth(at).unwrap().starts_with(line), "{needle}");
    }
}

#[test]
fn a_rename_reaches_every_file() {
    let rules = "arc 0.1.0\n\nrule wide {\n  for f in foot\n  check f.d > 1 mm\n}\n";
    let mut talk = Talk::new(&[("foot.arcl", FOOT), ("shop.arql", rules)]);
    talk.open("post.arcl", POST);
    let found = talk.ask(
        "textDocument/rename",
        "post.arcl",
        "d = stem.d + 20",
        json!({ "newName": "wide" }),
    );
    let mut counts: Vec<(String, usize)> = found["changes"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(uri, edits)| {
            let name = uri.rsplit('/').next().unwrap().to_owned();
            (name, edits.as_array().unwrap().len())
        })
        .collect();
    counts.sort();
    let wanted = [("foot.arcl", 2), ("post.arcl", 1), ("shop.arql", 1)];
    assert_eq!(counts, wanted.map(|(name, count)| (name.to_owned(), count)));
    let stem = json!({ "newName": "rod" });
    let found = talk.ask("textDocument/rename", "post.arcl", "stem = ", stem);
    let edits = found["changes"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap();
    assert_eq!(edits.as_array().unwrap().len(), 6);
    for (needle, name, said) in [
        ("keyway {", "slot", "is built in"),
        ("stem = ", "base", "already uses the name"),
        ("stem = ", "join", "is not a name"),
    ] {
        let wrong = talk.refused("post.arcl", needle, name);
        assert!(wrong.contains(said), "{wrong}");
    }
}

#[test]
fn half_typed_text_completes() {
    let mut talk = Talk::new(&[("foot.arcl", FOOT)]);
    talk.open("post.arcl", POST);
    let line = "  join stem on base.end\n";
    for (typed, has, not) in [
        ("  x = cylinder { d = 5 mm, le|", "length", "d"),
        ("  x = foot { |", "d", "plate"),
        ("  join stem on base.|", "plate", "length"),
        ("  join stem on base.plate.|", "side", "stem"),
        ("  join stem on |", "base", "height"),
        ("  x = 20 m|", "mm", "stem"),
        ("  x = gea|", "gear", "mm"),
        ("  x = stem.|", "d", "height"),
        ("  in x: |", "length", "stem"),
        ("  in x = 3 kN |", "assumed", "across"),
        ("  join stem on base { |", "across", "d"),
        ("  cae = { frame = { |", "nodes", "views"),
        ("  cad = { marks = [{ |", "datum", "views"),
        ("  cad = { views = [\"|", "section_top", "stem"),
        ("  cad = { open = { of = \"base.|", "plate", "stem"),
    ] {
        talk.set(
            "post.arcl",
            &POST.replace(line, &format!("{}\n", typed.replace('|', ""))),
        );
        let end = talk.after("post.arcl", &typed.replace('|', ""));
        let found = talk.at("textDocument/completion", "post.arcl", end, json!({}));
        let found = labels(&found);
        assert!(found.contains(&has), "{typed}: {found:?}");
        assert!(!found.contains(&not), "{typed}: {found:?}");
    }
    talk.set("post.arcl", &POST.replace(line, "  x = gea\n"));
    let end = talk.after("post.arcl", "  x = gea");
    let found = talk.at("textDocument/completion", "post.arcl", end, json!({}));
    let gear = found
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["label"] == "gear");
    let import = &gear.unwrap()["additionalTextEdits"][0];
    assert_eq!(import["newText"], "\nuse std/gear");
    assert_eq!(import["range"]["start"]["line"], 3);
}

#[test]
fn columns_count_as_the_editor_counts_them() {
    let mut talk = Talk::new(&[]);
    let text = "arc 0.1.0\n\npart p {\n  body = cylinder { d = 5 mm, length = 9 mm }\n  t = [\"\u{d8}\u{1f600}\", body.dd]\n}\n";
    talk.open("p.arcl", text);
    let found = talk.faults("p.arcl");
    let start = &found[0]["range"]["start"];
    assert_eq!(
        (start["line"].clone(), start["character"].clone()),
        (json!(4), json!(19))
    );
    talk.edit("p.arcl", "body.dd]", "body.d]");
    assert!(talk.faults("p.arcl").is_empty());
    let hover = talk.hover("p.arcl", "body.d]");
    assert!(hover.contains("cylinder"), "{hover}");
}

#[test]
fn rules_are_checked_and_completed() {
    let mut talk = Talk::new(&[]);
    let text = "arc 0.1.0\n\nrule wall {\n  for t in tube\n  check t.boer > 1 mm\n}\n";
    talk.open("shop.arql", text);
    let found = talk.faults("shop.arql");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(messages(&found)[0].contains("t.boer"));
    let end = talk.after("shop.arql", "check t.");
    let found = talk.at("textDocument/completion", "shop.arql", end, json!({}));
    assert!(labels(&found).contains(&"bore"));
    talk.edit("shop.arql", "boer", "bore");
    assert!(talk.faults("shop.arql").is_empty());
}

#[test]
fn a_save_finds_clashes_and_an_edit_drops_them() {
    let mut talk = Talk::new(&[]);
    let text = "arc 0.1.0\n\npart two {\n  a = one {}\n  b = one {}\n  join b on a { at = 2 mm }\n}\n\npart one {\n  body = cylinder { d = 5 mm, length = 9 mm }\n}\n";
    talk.open("two.arcl", text);
    assert!(talk.faults("two.arcl").is_empty());
    talk.save("two.arcl");
    let found = talk.faults("two.arcl");
    assert!(
        messages(&found)[0].contains("are in the same place"),
        "{found:?}"
    );
    talk.edit("two.arcl", "at = 2 mm", "at = 9 mm");
    assert!(talk.faults("two.arcl").is_empty());
}

#[test]
fn a_cancelled_request_is_not_worked_out() {
    let mut talk = Talk::new(&[("foot.arcl", FOOT)]);
    talk.open("post.arcl", POST);
    assert_eq!(talk.cancelled("post.arcl", 40), 40);
}

#[test]
fn outline_colours_and_layout_follow_the_text() {
    let mut talk = Talk::new(&[("foot.arcl", FOOT)]);
    talk.open("post.arcl", &POST.replace("d = 40 mm", "d=40 mm"));
    let outline = talk.whole("textDocument/documentSymbol", "post.arcl");
    assert_eq!(outline[0]["name"], "post");
    assert_eq!(outline[0]["children"].as_array().unwrap().len(), 5);
    let colours = talk.whole("textDocument/semanticTokens/full", "post.arcl");
    assert_eq!(colours["data"].as_array().unwrap().len() % 5, 0);
    let edits = talk.whole("textDocument/formatting", "post.arcl");
    assert_eq!(edits[0]["newText"], POST);
}

fn expected(said: &str) -> Vec<String> {
    let names = said
        .split("expected")
        .nth(1)
        .unwrap_or_else(|| panic!("{said}"));
    let mut names: Vec<String> = names
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    names.sort();
    names
}

fn listed(path: &[&str]) -> Vec<String> {
    let mut words = host()
        .hints
        .iter()
        .find(|hint| hint.name == path[0])
        .unwrap()
        .words;
    for name in &path[1..] {
        let word = words.iter().find(|word| word.name == *name).unwrap();
        let arc::Holds::Record(inner) = word.holds else {
            panic!("{path:?}");
        };
        words = inner;
    }
    let mut names: Vec<String> = words.iter().map(|word| word.name.to_owned()).collect();
    names.sort();
    names
}

fn design(record: &str) -> arc::Design {
    let text = format!(
        "arc 0.1.0\n\npart p {{\n  body = block {{ length = 9 mm, width = 9 mm, height = 9 mm }}\n  {record}\n}}\n"
    );
    let record = Record::new([("p.arcl".to_owned(), text)].into_iter().collect());
    record.design("p.arcl", None).unwrap()
}

#[test]
fn each_word_list_is_what_its_engine_reads() {
    for (path, record) in [
        (
            &["cae"][..],
            "cae = { frame = { nodes = [], materials = [], sections = [], members = [] }, zz = 1 }",
        ),
        (&["cae", "frame"], "cae = { frame = { zz = 1 } }"),
        (
            &["cae", "frame", "nodes"],
            "cae = { frame = { nodes = [{ zz = 1 }] } }",
        ),
        (
            &["cae", "frame", "materials"],
            "cae = { frame = { materials = [{ zz = 1 }] } }",
        ),
        (
            &["cae", "frame", "members"],
            "cae = { frame = { members = [{ zz = 1 }] } }",
        ),
        (
            &["cae", "frame", "supports"],
            "cae = { frame = { supports = [{ zz = 1 }] } }",
        ),
        (
            &["cae", "load_case"],
            "cae = { load_case = { zz = 1 }, frame = { nodes = [], materials = [], sections = [], members = [] } }",
        ),
        (&["cfd", "fluid"], "cfd = { runs = [], fluid = { zz = 1 } }"),
        (&["cfd", "runs"], "cfd = { runs = [{ zz = 1 }] }"),
        (
            &["cfd", "marks"],
            "cfd = { runs = [], marks = [{ zz = 1 }] }",
        ),
        (&["cfd", "branches"], "cfd = { branches = [{ zz = 1 }] }"),
        (
            &["cfd", "flow_cases"],
            "cfd = { runs = [], flow_cases = [{ zz = 1 }] }",
        ),
        (
            &["cfd", "heat_sinks"],
            "cfd = { branches = [], heat_sinks = [{ zz = 1 }] }",
        ),
        (&["dfm", "shop"], "dfm = { shop = { zz = 1 } }"),
        (&["cam", "stock"], "cam = { stock = { zz = 1 } }"),
    ] {
        let engine = ENGINES
            .iter()
            .find(|engine| engine.hint == path[0])
            .unwrap();
        let said = (engine.check)(&design(record)).unwrap_err().message;
        assert_eq!(listed(path), expected(&said), "{path:?}");
    }
    let text = "arc 0.1.0\n\npart p {\n  body = block { length = 9 mm, width = 9 mm, height = 9 mm }\n  cad = { scal = 1 }\n}\n";
    let record = Record::new(
        [("p.arcl".to_owned(), text.to_owned())]
            .into_iter()
            .collect(),
    );
    let notes = format!(
        "{:?}",
        record.draw("p.arcl", None, Form::Svg).unwrap().notes
    );
    assert!(notes.contains("`p.cad.scal` was ignored"), "{notes}");
    let suggested = notes
        .split("did you mean ")
        .nth(1)
        .and_then(|rest| rest.split('?').next())
        .unwrap_or_default();
    let mut suggested: Vec<&str> = suggested
        .split(", ")
        .map(|name| name.trim_matches('`'))
        .collect();
    suggested.sort_unstable();
    assert_eq!(suggested, ["scale"], "{notes}");
}

#[test]
fn deprecated_flag_fix_tracks_the_open_version_and_refuses_collisions() {
    let mut talk = Talk::new(&[]);
    let file = "tank.arcl";
    let text = "arc 0.1.0\npart tank {\n  body = cylinder { d = 30 mm, length = 50 mm }\n  cad = { oil = false }\n}\n";
    talk.open(file, text);
    let faults = talk.faults(file);
    let warning = faults.iter().find(|d| d["code"] == "ARC1002").unwrap();
    let ask = |talk: &mut Talk, kind: &str| {
        talk.at(
            "textDocument/codeAction",
            file,
            Json::Null,
            json!({
                "range": warning["range"], "context": {"diagnostics":[warning], "only":[kind]}
            }),
        )
    };
    assert_eq!(ask(&mut talk, "refactor"), json!([]));
    let fix = ask(&mut talk, "quickfix");
    let change = &fix[0]["edit"]["documentChanges"][0];
    assert_eq!(change["textDocument"]["version"], 1);
    assert_eq!(
        change["edits"],
        json!([{"range":warning["range"],"newText":"medium"}])
    );
    for value in [
        "oil = false, medium = false",
        "oil = {}",
        "oil = false, oil = true",
        "medium = false",
    ] {
        talk.set(file, &text.replace("oil = false", value));
        assert_eq!(ask(&mut talk, "quickfix"), json!([]));
    }
    talk.set(file, text);
    assert_eq!(
        ask(&mut talk, "quickfix")[0]["edit"]["documentChanges"][0]["textDocument"]["version"],
        6
    );
}

#[test]
fn rule_bindings_are_local_even_when_rule_names_repeat() {
    let mut talk = Talk::new(&[]);
    let file = "shop.arql";
    let text = "arc 0.1.0\nrule wall {\n  for t in tube\n  check t.bore > 1 mm\n}\nrule wall {\n  for t in cylinder\n  check t.d > 2 mm\n}\nrule size {\n  for b in block\n  check b.width > 2 mm\n}\n";
    talk.open(file, text);
    let renamed = talk.ask(
        "textDocument/rename",
        file,
        "t.d >",
        json!({"newName":"rod"}),
    );
    let edits = renamed["changes"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()
        .as_array()
        .unwrap();
    let lines: Vec<_> = edits
        .iter()
        .map(|edit| edit["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, [6, 7]);
    assert!(talk.hover(file, "t.d >").contains("cylinder"));
    let found = talk.ask("textDocument/definition", file, "t.d >", json!({}));
    assert_eq!(found["range"]["start"]["line"], 6);
    assert!(talk.refused(file, "size {", "wall").contains("already"));
    talk.set(
        file,
        "arc 0.1.0\nrule wall {\n  for t in tube, t in cylinder\n  check t.d > 2 mm\n}\n",
    );
    assert!(talk.refused(file, "t.d >", "rod").contains("ambiguous"));
}
