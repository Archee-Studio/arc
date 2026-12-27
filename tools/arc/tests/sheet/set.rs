use std::fs;
use std::path::PathBuf;
use std::process::Command;

use acadrust::entities::EntityType;
use acadrust::objects::ObjectType;
use acadrust::{CadDocument, DxfReader, DxfWriter};

const RIG: &str = "arc 0.1.0\n\npart post {\n  name = \"Post\"\n  material = \"C45\"\n  body = cylinder { d = 40 mm, length = 90 mm }\n  neck = cylinder { d = 25 mm, length = 60 mm }\n  join neck.start on body.end\n  tip = cylinder { d = 18 mm, length = 30 mm }\n  join tip.start on neck.end\n}\n\npart plate {\n  name = \"Plate\"\n  material = \"C45\"\n  body = block { length = 900 mm, width = 500 mm, height = 30 mm }\n  hole = cylinder { d = 60 mm, length = 30 mm, cut = true }\n  join hole in body.top { left = 200 mm, front = 150 mm }\n}\n\npart rig {\n  cad = { general = \"ISO 2768-mK\" }\n  base = plate {}\n  post = post {}\n  join post.body.start on base.body.top\n}\n";

fn arc(args: &[&str]) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let said = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    (done.status.success(), said)
}

fn made(args: &[&str]) -> String {
    let (good, said) = arc(args);
    assert!(good, "{args:?}: {said}");
    said
}

struct Room {
    folder: PathBuf,
}

impl Room {
    fn new(name: &str) -> Self {
        let folder = crate::place::own(module_path!()).join(format!("set_{name}"));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("rig.arcl"), RIG).unwrap();
        Self { folder }
    }

    fn at(&self, name: &str) -> String {
        self.folder.join(name).to_str().unwrap().to_owned()
    }

    fn set(&self, to: &str) -> String {
        let out = self.at("set.dxf");
        made(&[
            "render",
            &self.at("rig.arcl"),
            "--part",
            "rig.post,rig.base",
            "--to",
            to,
            "-o",
            &out,
        ])
    }
}

fn read(path: &str) -> CadDocument {
    DxfReader::from_file(path).unwrap().read().unwrap()
}

fn pages(path: &str) -> usize {
    let bytes = fs::read(path).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    text.matches("/MediaBox").count()
}

fn layouts(doc: &CadDocument) -> Vec<(i16, String, f64)> {
    let all = doc.objects.values().filter_map(|own| match own {
        ObjectType::Layout(own) if own.name != "Model" => {
            Some((own.tab_order, own.name.clone(), own.paper_width))
        }
        _ => None,
    });
    let mut all: Vec<_> = all.collect();
    all.sort_by_key(|own| own.0);
    all
}

#[test]
fn chosen_parts_make_one_file_with_a_sheet_each() {
    let room = Room::new("one");
    let said = room.set("dxf,pdf");
    assert!(said.contains("set.dxf  2 sheets: rig.post (A"), "{said}");
    assert_eq!(pages(&room.at("set.pdf")), 2);
    let names: Vec<String> = layouts(&read(&room.at("set.dxf")))
        .into_iter()
        .map(|own| own.1)
        .collect();
    assert_eq!(names, ["rig.post", "rig.base"]);
    let texts = made(&["read", &room.at("set.dxf"), "texts"]);
    assert!(texts.contains("1/2") && texts.contains("2/2"), "{texts}");
    let again = room.at("again.pdf");
    made(&["render", &room.at("set.dxf"), "--to", "pdf", "-o", &again]);
    assert_eq!(pages(&again), 2);
}

#[test]
fn a_set_measures_what_its_single_sheets_measure() {
    let room = Room::new("sizes");
    room.set("dxf");
    let sizes = |path: &str| {
        let doc = read(path);
        let all = doc.entities().filter_map(|own| match own {
            EntityType::Dimension(own) => Some(format!("{:.3}", own.measurement())),
            _ => None,
        });
        let mut all: Vec<String> = all.collect();
        all.sort();
        all
    };
    let mut apart = Vec::new();
    for part in ["rig.post", "rig.base"] {
        let out = room.at(&format!("{part}.dxf"));
        made(&["render", &room.at("rig.arcl"), "--part", part, "-o", &out]);
        apart.extend(sizes(&out));
    }
    apart.sort();
    assert!(apart.len() > 4, "{apart:?}");
    assert_eq!(sizes(&room.at("set.dxf")), apart);
}

#[test]
fn the_check_reads_each_sheet_of_a_set_alone() {
    let room = Room::new("check");
    room.set("dxf");
    let set = room.at("set.dxf");
    let said = made(&["verify", &set]);
    assert!(said.contains("checked: 2 sheets"), "{said}");
    assert!(
        !said.contains("overlap") && !said.contains("an assembly"),
        "{said}"
    );
    let views = |name: &str| made(&["read", &set, "views", "--layout", name]);
    let whole = made(&["read", &set, "views"]);
    assert!(
        whole.contains("sheets in the file: rig.post, rig.base"),
        "{whole}"
    );
    assert_ne!(views("rig.post"), views("rig.base"));
    let (good, said) = arc(&["read", &set, "views", "--layout", "rig.none"]);
    assert!(
        !good && said.contains("use one of rig.post, rig.base"),
        "{said}"
    );
}

#[test]
fn sheets_merged_on_top_of_each_other_fail_the_check() {
    let room = Room::new("piled");
    let long = RIG
        .replace("d = 40 mm, length = 90 mm", "d = 200 mm, length = 900 mm")
        .replace("length = 900 mm, width", "length = 1000 mm, width")
        .replace("d = 25 mm, length = 60 mm", "d = 120 mm, length = 200 mm")
        .replace(
            "material = \"C45\"",
            "material = \"C45\"\n  cad = { scale = 0.2, sheet = \"A2\" }",
        );
    fs::write(room.folder.join("rig.arcl"), long).unwrap();
    let mut both = Vec::new();
    for part in ["rig.post", "rig.base"] {
        let out = room.at(&format!("{part}.dxf"));
        made(&["render", &room.at("rig.arcl"), "--part", part, "-o", &out]);
        made(&["verify", &out]);
        both.push(read(&out));
    }
    let second = both.pop().unwrap();
    let mut first = both.pop().unwrap();
    for entity in second.model_space_entities() {
        if matches!(
            entity,
            EntityType::Line(_) | EntityType::Circle(_) | EntityType::Arc(_)
        ) {
            let mut entity = entity.clone();
            entity.common_mut().handle = acadrust::types::Handle::NULL;
            first.add_entity(entity).unwrap();
        }
    }
    let piled = room.at("piled.dxf");
    fs::write(&piled, DxfWriter::new(&first).write_to_vec().unwrap()).unwrap();
    let (good, said) = arc(&["verify", &piled]);
    assert!(
        !good && said.contains("drawn on top of each other"),
        "{said}"
    );
}

#[test]
fn one_part_named_twice_is_the_single_sheet() {
    let room = Room::new("single");
    let (one, two) = (room.at("one.dxf"), room.at("two.dxf"));
    made(&[
        "render",
        &room.at("rig.arcl"),
        "--part",
        "rig.post",
        "-o",
        &one,
    ]);
    made(&[
        "render",
        &room.at("rig.arcl"),
        "--part",
        "rig.post",
        "--part",
        "rig.post",
        "-o",
        &two,
    ]);
    assert_eq!(fs::read(one).unwrap(), fs::read(two).unwrap());
}

#[test]
fn a_picture_of_a_set_is_one_file_per_part() {
    let room = Room::new("picture");
    let said = room.set("pdf,svg");
    assert!(
        said.contains("set.rig.post.svg") && said.contains("set.rig.base.svg"),
        "{said}"
    );
    assert_eq!(pages(&room.at("set.pdf")), 2);
}

#[test]
fn a_wrong_form_names_the_right_one() {
    let room = Room::new("wrong");
    let rig = room.at("rig.arcl");
    let (good, said) = arc(&[
        "render",
        &rig,
        "--part",
        "rig.post,rig.base",
        "--view",
        "front",
    ]);
    assert!(
        !good && said.contains("--part rig.post,rig.base --to dxf,pdf -o set.dxf"),
        "{said}"
    );
    let (good, said) = arc(&["render", &rig, "--parts", "-o", &room.at("all.dxf")]);
    assert!(!good && said.contains("--part A,B --to dxf,pdf"), "{said}");
    let (good, said) = arc(&["render", &rig, "--part", "rig.post,rig.none"]);
    assert!(!good && said.contains("none"), "{said}");
}
