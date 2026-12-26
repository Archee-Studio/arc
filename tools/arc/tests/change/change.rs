use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use acadrust::entities::{Dimension, EntityType};
use acadrust::{CadDocument, DwgReader, DxfReader};

const PLATE: &str = "arc 0.1.0

part plate {
  cad = { views = [\"left\"], scale = 1 }
  body = extrude { outline = [[0 mm, 0 mm], [160 mm, 0 mm], [160 mm, 90 mm], [0 mm, 90 mm]], length = 12 mm }
  bore = cylinder { d = 50 mm, length = 12 mm, cut = true }
  join bore in body.end { at = 80 mm, across = 45 mm }
}
";

fn arc(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.code().unwrap(), String::from_utf8(text).unwrap())
}

fn spot(name: &str, text: &str) -> String {
    let path = crate::place::own(module_path!()).join(name);
    if !text.is_empty() {
        fs::write(&path, text).unwrap();
    }
    path.to_str().unwrap().to_owned()
}

fn sheet(name: &str, end: &str) -> String {
    let file = spot(
        &format!("{name}.arcl"),
        &PLATE.replace("part plate", &format!("part {name}")),
    );
    let out = spot(&format!("{name}.{end}"), "");
    let (code, text) = arc(&["render", &file, "--to", end, "-o", &out]);
    assert_eq!(code, 0, "{text}");
    out
}

fn open(path: &str) -> CadDocument {
    if path.ends_with("dwg") {
        DwgReader::from_file(path).unwrap().read().unwrap()
    } else {
        DxfReader::from_file(path).unwrap().read().unwrap()
    }
}

fn all(path: &str) -> BTreeMap<u64, EntityType> {
    let doc = open(path);
    doc.entities()
        .map(|own| (own.common().handle.value(), own.clone()))
        .collect()
}

fn changed(old: &str, new: &str) -> Vec<EntityType> {
    let before = all(old);
    let after = all(new).into_iter();
    after
        .filter(|(handle, own)| before.get(handle) != Some(own))
        .map(|(_, own)| own)
        .collect()
}

const BORE: &str = "arc 0.1.0

change bore {
  for c in circle
  where c.d == 50 mm
  check count == 1
  set c { d = 55 mm }
}
";

const SIZE: &str = "
change size {
  for s in size
  where s.value == 50 mm
  check count == 1
  set s { value = 55 mm }
}
";

#[test]
fn the_change_to_copy_works_on_a_drawing() {
    let (_, page) = arc(&["--skill", "autocad", "all"]);
    let block = page.split("```arql\n").nth(1).unwrap();
    let block = block.split("```").next().unwrap();
    let edit = spot("page.arql", &block.replace("OBJECT", "OUTLINE"));
    let noted = PLATE.replace("scale = 1", "scale = 1, notes = [\"Material S235\"]");
    let file = spot("page.arcl", &noted.replace("part plate", "part page"));
    let drawn = spot("page.dxf", "");
    assert_eq!(arc(&["render", &file, "-o", &drawn]).0, 0);
    let (code, said) = arc(&["verify", &drawn, &edit]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("changed 1 circle, 1 size, 1 text"), "{said}");
}

#[test]
fn a_fit_beside_a_diameter_keeps_its_sign() {
    for text in ["<> H7", "<>"] {
        let body = SIZE.replace(
            "value = 55 mm",
            &format!("text = swap(s.text, \"<>\", \"{text}\")"),
        );
        let edit = spot("fit.arql", &format!("arc 0.1.0\n{body}"));
        let (code, said) = arc(&["verify", &sheet("fit", "dwg"), &edit]);
        assert_eq!(code, 0, "{said}");
        assert!(text == "<>" || said.contains("-> \"⌀50 H7\""), "{said}");
    }
}

#[test]
fn a_bore_and_its_size_change_and_all_else_stays() {
    for end in ["dxf", "dwg"] {
        let old = sheet(&format!("bore_{end}"), end);
        let new = spot(&format!("bored.{end}"), "");
        let alone = spot("alone.arql", BORE);
        let (code, text) = arc(&["verify", &old, &alone]);
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("did not follow"), "{text}");
        let edit = spot("bore.arql", &format!("{BORE}{SIZE}"));
        let (code, text) = arc(&["render", &old, "--change", &edit, "-o", &new]);
        assert_eq!(code, 0, "{text}");
        assert!(!text.contains("did not follow"), "{text}");
        let mut kinds: Vec<String> = Vec::new();
        for own in changed(&old, &new) {
            match &own {
                EntityType::Circle(own) => assert!((own.radius - 27.5).abs() < 1e-9),
                EntityType::Dimension(own) => {
                    let value = match &**own {
                        Dimension::Diameter(own) => own.measurement(),
                        Dimension::Linear(own) => own.measurement(),
                        _ => 0.0,
                    };
                    assert!((value - 55.0).abs() < 1e-6, "{value}");
                }
                EntityType::Text(own) => assert!(own.value.contains("55"), "{}", own.value),
                EntityType::MText(own) => assert!(own.value.contains("55"), "{}", own.value),
                _ => continue,
            }
            kinds.push(own.as_entity().entity_type().to_owned());
        }
        assert_eq!(kinds.len(), 3, "{end}: {kinds:?}");
        assert_eq!(all(&old).len(), all(&new).len());
    }
}

#[test]
fn a_dxf_keeps_every_other_line() {
    let old = sheet("lines", "dxf");
    let new = spot("lined.dxf", "");
    let edit = spot("lines.arql", BORE);
    let (code, text) = arc(&["render", &old, "--change", &edit, "-o", &new]);
    assert_eq!(code, 0, "{text}");
    let (old, new) = (fs::read(&old).unwrap(), fs::read(&new).unwrap());
    let split =
        |text: &[u8]| -> Vec<Vec<u8>> { text.split(|c| *c == b'\n').map(<[u8]>::to_vec).collect() };
    let (old, new) = (split(&old), split(&new));
    assert_eq!(old.len(), new.len());
    let moved = old.iter().zip(&new).filter(|(a, b)| a != b).count();
    assert_eq!(moved, 1);
}

#[test]
fn a_copied_size_has_its_own_picture_and_a_deleted_one_takes_it_along() {
    let old = sheet("pictures", "dxf");
    let pictures = |path: &str| {
        let doc = open(path);
        let own = doc
            .block_records
            .iter()
            .filter(|own| own.name.starts_with("*D"));
        own.count()
    };
    let edit = |act: &str| {
        spot(
            "pictures.arql",
            &format!(
                "arc 0.1.0\n\nchange one {{\n  for s in size\n  where s.value == 50 mm\n  {act}\n}}\n"
            ),
        )
    };
    let count = pictures(&old);
    for (act, wanted) in [
        ("copy s { by = [0 mm, 9 mm], count = 2 }", count + 2),
        ("delete s", count - 1),
    ] {
        let new = spot("pictured.dxf", "");
        let (code, text) = arc(&["render", &old, "--change", &edit(act), "-o", &new]);
        assert_eq!(code, 0, "{text}");
        assert_eq!(pictures(&new), wanted, "{act}");
    }
}

#[test]
fn what_cannot_be_done_is_said_and_nothing_is_written() {
    let old = sheet("refused", "dwg");
    let new = spot("never.dwg", "");
    for (body, wanted) in [
        (
            "for c in circle\n  where c.d == 51 mm\n  set c { d = 5 mm }",
            "finds nothing",
        ),
        (
            "for l in line\n  check count == 1\n  delete l",
            "does not hold",
        ),
        (
            "for c in circle\n  set c { layer = \"NOWHERE\" }",
            "no layer `NOWHERE`",
        ),
        ("for c in circle\n  set c { text = \"a\" }", "cannot be set"),
        ("for c in circles\n  delete c", "did you mean `circle`"),
        (
            "for c in circle\n  where c.diameter > 1 mm\n  delete c",
            "there is no `c.diameter`",
        ),
        (
            "for s in style\n  where s.name == \"Standard\"\n  set s { name = \"B\" }",
            "keeps its name",
        ),
        ("set c { d = 5 mm }", "does not say what it is for"),
        ("for c in circle\n  move c { turn = 5 deg }", "need `about`"),
    ] {
        let edit = spot(
            "refused.arql",
            &format!("arc 0.1.0\n\nchange it {{\n  {body}\n}}\n"),
        );
        let (code, text) = arc(&["render", &old, "--change", &edit, "-o", &new]);
        assert_eq!(code, 2, "{text}");
        assert!(text.contains(wanted), "{wanted}: {text}");
        assert!(!Path::new(&new).exists());
    }
    let edit = spot("same.arql", BORE);
    let (code, text) = arc(&["render", &old, "--change", &edit, "-o", &old]);
    assert!(code == 2 && text.contains("the drawing itself"), "{text}");
}

#[test]
fn the_other_view_of_a_changed_bore_is_named_with_the_move_that_fixes_it() {
    let file = spot(
        "pair.arcl",
        &PLATE.replace("views = [", "views = [\"front\", "),
    );
    let old = spot("pair.dxf", "");
    let (code, text) = arc(&["render", &file, "--to", "dxf", "-o", &old]);
    assert_eq!(code, 0, "{text}");
    let moved = BORE.replace("set c { d = 55 mm }", "move c { by = [3 mm, 4 mm] }");
    for (name, edit) in [("wider", BORE.to_owned()), ("moved", moved)] {
        let first = spot(&format!("{name}.arql"), &edit);
        let (code, text) = arc(&["verify", &old, &first]);
        assert_eq!(code, 0, "{text}");
        let start = text.find("change follow_").unwrap();
        let more: String = text[start..]
            .lines()
            .take_while(|line| line.starts_with([' ', '}']) || line.starts_with("change follow_"))
            .map(|line| format!("{line}\n"))
            .collect();
        let both = spot(&format!("{name}_both.arql"), &format!("{edit}\n{more}"));
        let (code, text) = arc(&["verify", &old, &both]);
        assert_eq!(code, 0, "{text}");
        assert!(!text.contains("the same feature"), "{text}");
        let new = spot(&format!("{name}.dxf"), "");
        let (code, text) = arc(&["render", &old, "--change", &both, "-o", &new]);
        assert_eq!(code, 0, "{text}");
        let (_, text) = arc(&["verify", &new]);
        assert!(!text.contains("views disagree"), "{text}");
    }
}

const SPARSE: &str = "0
SECTION
2
HEADER
9
$ACADVER
1
AC1015
9
$HANDSEED
5
FF
0
ENDSEC
0
SECTION
2
ENTITIES
0
SPLINE
5
2F
100
AcDbEntity
8
0
100
AcDbSpline
70
0
71
3
72
0
73
0
74
4
11
0.0
21
0.0
31
0.0
11
20.0
21
10.0
31
0.0
11
40.0
21
0.0
31
0.0
11
60.0
21
15.0
31
0.0
0
LWPOLYLINE
5
30
100
AcDbEntity
8
0
100
AcDbPolyline
90
3
70
0
10
0.0
20
0.0
10
10.0
20
0.0
42
0.5
10
20.0
20
0.0
0
ENDSEC
0
EOF
";

fn tags(path: &str, kind: &str) -> Vec<(String, String)> {
    let text = fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut inside = false;
    let pairs = lines.chunks(2).filter_map(|pair| {
        let [code, value] = pair else { return None };
        if *code == "0" {
            inside = *value == kind;
        }
        inside.then(|| ((*code).to_owned(), (*value).to_owned()))
    });
    pairs.collect()
}

#[test]
fn a_moved_object_is_written_whole_when_its_file_leaves_things_out() {
    let old = spot("sparse.dxf", SPARSE);
    let new = spot("sparse_moved.dxf", "");
    let body = "for e in entity\n  move e { by = [100 mm, 0 mm] }";
    let edit = spot(
        "sparse.arql",
        &format!("arc 0.1.0\n\nchange it {{\n  {body}\n}}\n"),
    );
    let (code, text) = arc(&["render", &old, "--change", &edit, "-o", &new]);
    assert_eq!(code, 0, "{text}");
    let count = |list: &[(String, String)], code: &str| {
        list.iter()
            .filter(|(own, _)| own == code)
            .count()
            .to_string()
    };
    let spline = tags(&new, "SPLINE");
    for (told, item) in [("72", "40"), ("73", "10"), ("74", "11")] {
        let held = spline.iter().find(|(code, _)| code == told).unwrap();
        assert_eq!(held.1, count(&spline, item), "{told}");
    }
    for (x, y) in [("10", "20"), ("11", "21")] {
        assert_eq!(count(&spline, x), count(&spline, y));
    }
    let after = all(&new).into_values();
    let bulges: Vec<f64> = after
        .filter_map(|own| match own {
            EntityType::LwPolyline(own) => Some(own),
            _ => None,
        })
        .flat_map(|own| own.vertices.into_iter().map(|one| one.bulge))
        .collect();
    assert_eq!(bulges, [0.0, 0.5, 0.0]);
}

#[test]
fn a_mark_put_on_a_drawing_is_written_with_its_text_and_nothing_else_changes() {
    let edit = spot(
        "mark.arql",
        "arc 0.1.0\n\nchange mark {\n  for c in circle\n  where c.d == 50 mm\n  check count == 1\n  add mark { ra = 1.6, place = [c.right + 20 mm, c.top] }\n}\n",
    );
    for end in ["dxf", "dwg"] {
        let old = sheet("mark", end);
        let new = spot(&format!("mark_new.{end}"), "");
        let (code, said) = arc(&["render", &old, "--change", &edit, "-o", &new]);
        assert_eq!(code, 0, "{said}");
        let fresh = changed(&old, &new);
        let texts: Vec<&str> = fresh
            .iter()
            .filter_map(|own| match own {
                EntityType::Insert(own) => own.attributes.first(),
                _ => None,
            })
            .map(|held| held.value.as_str())
            .collect();
        assert_eq!(texts, ["Ra 1.6"], "{end}");
    }
}
