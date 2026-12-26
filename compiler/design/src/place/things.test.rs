use super::{Lookup, Things};

#[test]
fn child_index_keeps_first_match_and_diagnostic_order() {
    let rows = ["leg", "top", "leg", "bolt"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| (name.to_owned(), i + 5))
        .collect();
    let things = Things::new(rows);
    assert_eq!(
        things.names().collect::<Vec<_>>(),
        ["leg", "top", "leg", "bolt"]
    );
    assert_eq!(things.locate("leg"), Some((0, 5)));
    assert_eq!(things.locate("bolt"), Some((3, 8)));
    assert_eq!(things.locate("lid"), None);
}
