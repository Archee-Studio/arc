use super::{cut, overall, told};
use crate::flat::{Ink, P2};
use crate::paper::{Anchor, Item, Words};

fn words(text: &str) -> Item {
    Item::Words(Words {
        at: P2::new(0.0, 0.0),
        text: text.to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Dim,
    })
}

#[test]
fn an_overall_size_on_no_view_is_an_error() {
    let sizes = ["1126.4", "640", "815"].map(str::to_owned);
    let items = [words("640"), words("815")];
    let lost = overall(&sizes, &items).unwrap();
    assert!(lost.starts_with("error: "), "{lost}");
    assert!(lost.contains("1126.4") && !lost.contains("640"), "{lost}");
    assert!(overall(&sizes, &[words("1126.4"), words("640"), words("815")]).is_none());
}

#[test]
fn a_fit_left_out_names_the_cut_to_add_and_is_no_error() {
    let lost = ["\u{2300}60 k6".to_owned()];
    let fix = cut(None, || {
        "add the view `section_top` to cad.views".to_owned()
    });
    let said = told(&lost, &[], &fix).next().unwrap();
    assert_eq!(
        said,
        "no cut runs along the fitted seats \u{2300}60 k6; add the view `section_top` to cad.views"
    );
}
