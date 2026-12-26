use arc_design::{Library, design};
use arc_syntax::store::{read, write};

use crate::{Sheet, compose};

#[test]
fn a_composed_sheet_reads_back_whole() {
    let text = include_str!("../../../tools/arc/tests/parts/shaft.arcl");
    let library = Library::load("shaft.arcl", &|_| Some(text.to_owned()));
    let library = library.unwrap_or_else(|_| panic!("the shaft reads"));
    let (design, bodies) = design(&library, None).unwrap_or_else(|_| panic!("the shaft works out"));
    let (sheet, _) = compose(&design, &bodies, &Vec::new);
    assert!(!sheet.items.is_empty());
    let bytes = write(&sheet).unwrap_or_default();
    let back: Option<Sheet> = read(&bytes).ok();
    assert_eq!(back, Some(sheet));
}
