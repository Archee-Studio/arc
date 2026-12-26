use super::{Origin, SOURCE, Share, origin};
use std::path::Path;

#[test]
fn the_folder_and_the_build_hold_the_same_files() {
    let root = Path::new(SOURCE);
    let folder = Share::read(
        Origin::Folder(root.join("std")),
        Origin::Folder(root.join("docs/guide")),
    );
    assert!(folder.parts.len() > 40, "{}", folder.parts.len());
    assert!(!folder.signs.is_empty() && !folder.words.is_empty());
    assert!(
        folder
            .page("guide")
            .is_some_and(|text| text.contains("## "))
    );
    if super::built::EMBEDDED {
        let built = Share::read(Origin::Embedded, Origin::Embedded);
        assert_eq!(built.parts, folder.parts);
        assert_eq!(built.rules, folder.rules);
        assert_eq!(built.words, folder.words);
        assert_eq!(built.signs, folder.signs);
        assert_eq!(built.pages, folder.pages);
    }
}

#[test]
fn a_set_folder_that_is_not_there_falls_back() {
    let lost = Path::new("/nowhere/std").to_path_buf();
    let found = origin(Some(lost.clone()), "std");
    assert!(
        matches!(found, Origin::Embedded | Origin::Folder(_)),
        "{found:?}"
    );
    assert_ne!(found, Origin::Folder(lost));
}

#[test]
fn a_missing_folder_says_where_arc_looked() {
    let lost = Origin::Missing(vec![Path::new("/nowhere/std").to_path_buf()]);
    let share = Share::read(lost.clone(), lost.clone());
    assert!(share.parts.is_empty() && share.page("guide").is_none());
    assert!(
        lost.missing().contains("/nowhere/std"),
        "{}",
        lost.missing()
    );
}
