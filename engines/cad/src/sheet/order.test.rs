use super::Order;
use arc_design::{Library, design};

#[test]
fn unknown_cad_bom_hint_points_to_cad_tables() {
    let text = "arc 0.1.0\npart plate {\n  cad = { bom = true }\n  body = block { length = 40 mm, width = 20 mm, height = 5 mm }\n}\n";
    let lib = Library::load("test", &|_| Some(text.to_owned())).expect("load");
    let root = design(&lib, None).expect("design").0.root;
    let mut order = Order {
        root: &root,
        plate: None,
        notes: Vec::new(),
        told: Vec::new(),
        owed: Vec::new(),
        more: None,
    };
    order.unknown();
    assert_eq!(order.notes.len(), 1);
    let note = &order.notes[0].0;
    assert!(note.contains("cad.bom"), "{note}");
    assert!(note.contains("cad.tables"), "{note}");
    assert!(note.contains("automatically"), "{note}");
}

#[test]
fn unknown_cad_hint_is_concise_and_suggests_top_matches() {
    let text = "arc 0.1.0\npart plate {\n  cad = { viws = [\"front\"], zzzzzzz = 1 }\n  body = block { length = 40 mm, width = 20 mm, height = 5 mm }\n}\n";
    let lib = Library::load("test", &|_| Some(text.to_owned())).expect("load");
    let root = design(&lib, None).expect("design").0.root;
    let mut order = Order {
        root: &root,
        plate: None,
        notes: Vec::new(),
        told: Vec::new(),
        owed: Vec::new(),
        more: None,
    };
    order.unknown();
    assert_eq!(order.notes.len(), 2);
    let typo = &order.notes[0].0;
    assert!(
        typo.contains("did you mean") && typo.contains("views"),
        "{typo}"
    );
    assert!(!typo.contains("tolerance_table"), "{typo}");
    let distant = &order.notes[1].0;
    assert!(distant.contains("arc --skill sheet"), "{distant}");
    assert!(!distant.contains("tolerance_table"), "{distant}");
}
