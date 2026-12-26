use super::*;

fn keys(ops: &str) -> Vec<Key> {
    let ops: Vec<SheetOp> = serde_json::from_str(ops).unwrap();
    named(&ops).into_iter().collect()
}

#[test]
fn an_op_names_its_edges_and_styles_but_not_what_the_batch_makes() {
    let found = keys(
        r#"[
            {"id":"1","kind":"create","params":{"cmd":"line","new_handles":["AB"],
              "items":[{"t":"L","layer":"Nét mảnh","lt":"Center","p":[0,0,1,0]}]}},
            {"id":"2","kind":"replace","handles":["2a"],
              "params":{"cmd":"trim","edges":["AB","1F"],"x":0,"y":0}},
            {"id":"3","kind":"layer","params":{"action":"current","name":"dim"}}
        ]"#,
    );
    assert_eq!(
        found,
        [
            Key::Entity(0x1F),
            Key::Entity(0x2A),
            Key::layer("DIM"),
            Key::layer("NÉT MẢNH"),
            Key::linetype("CENTER"),
            Key::CurrentLayer,
        ]
    );
}

#[test]
fn names_fold_as_the_drawing_folds_them() {
    assert_eq!(Name::new("ölçü"), Name::new("ÖLÇÜ"));
    assert_ne!(Name::new("Yazı"), Name::new("YAZI"));
}
