use super::marks;
use crate::store::Store;
use crate::view::{View, Wide};
use std::path::PathBuf;

#[test]
fn quoted_path_marks_skip_triple_quoted_strings() {
    let text = "arc 0.2.0\npart base {\n  room = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\npart p {\n  cad = { medium = { of = \"\"\"base.room\"\"\", high = 10 mm } }\n}\n";
    let mut store = Store::new(PathBuf::from("."), PathBuf::from("."));
    store.insert_open("test.arcl".to_owned(), text.to_owned());
    let Some(view) = View::new(&store, "test.arcl", &[], Wide::Open) else {
        unreachable!("expected view");
    };
    let found = marks(&view.parsed, view.library.as_ref(), &view.far, &[]);
    let bad = found.iter().find(|mark| {
        text.get(mark.span.start..mark.span.end)
            .is_some_and(|slice| slice.contains('"'))
    });
    assert!(bad.is_none(), "mark span included quote: {bad:?}");
}
