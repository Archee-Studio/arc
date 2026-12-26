use arc_solid::Body;
use arc_syntax::store::{read, write};

use crate::{Ask, Design, Library, attempt};

fn solved() -> (Design, Vec<Body>) {
    let text = include_str!("../../../../tools/arc/tests/parts/shaft.arcl");
    let library = Library::load("shaft.arcl", &|_| Some(text.to_owned()));
    let library = library.unwrap_or_else(|_| panic!("the part reads"));
    let ask = Ask {
        study: true,
        ..Ask::default()
    };
    attempt(&library, None, &ask).unwrap_or_else(|_| panic!("the part works out"))
}

#[test]
fn a_solved_design_reads_back_whole() {
    let (design, bodies) = solved();
    let bytes = write(&design).unwrap_or_default();
    let back: Option<Design> = read(&bytes).ok();
    assert_eq!(back.as_ref(), Some(&design));
    let bytes = write(&bodies).unwrap_or_default();
    let back: Option<Vec<Body>> = read(&bytes).ok();
    assert_eq!(back, Some(bodies));
}

#[test]
fn the_public_json_keeps_only_its_fields() {
    let (design, _) = solved();
    let json = serde_json::to_value(&design).unwrap_or_default();
    for hidden in ["bases", "meets", "study", "unread"] {
        assert!(json.get(hidden).is_none(), "{hidden} stays out of the json");
    }
    assert!(json.get("root").is_some());
}
