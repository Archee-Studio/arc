use super::scan;

#[test]
fn scans_directory_deterministically_with_filter() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("parts");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(
        dir.path().join("main.arcl"),
        "arc 0.1.0\n\npart frame {\n  in span = 120 mm\n  body = block { length = span, width = 40 mm, height = 20 mm }\n  check span >= 50 mm\n}\n",
    )
    .unwrap();
    std::fs::write(
        sub.join("pin.arcl"),
        "arc 0.1.0\n\npart pin {\n  in d: length = 12 mm\n  in len = 40 mm\n  body = cylinder { d = d, length = len }\n  shaft_r = d / 2\n  join body on body\n}\n",
    )
    .unwrap();

    let all = scan(dir.path(), None).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].file, "main.arcl");
    assert_eq!(all[0].part, "frame");
    assert_eq!(all[0].checks, 1);
    assert_eq!(all[0].joins, 0);
    assert!(
        all[0]
            .line
            .contains("main.arcl::frame(span = 120 mm) -> [body] | 1 checks | 0 joins")
    );
    assert_eq!(all[1].file, "parts/pin.arcl");
    assert_eq!(all[1].part, "pin");
    assert_eq!(all[1].joins, 1);
    assert_eq!(all[1].outputs, vec!["body", "shaft_r"]);

    let filtered = scan(dir.path(), Some("PIN")).unwrap();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].part, "pin");
}

#[test]
fn rejects_missing_path_and_non_arcl_file() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nope.arcl");
    assert!(scan(&missing, None).is_err());
    let txt = dir.path().join("note.txt");
    std::fs::write(&txt, "hello").unwrap();
    assert!(scan(&txt, None).is_err());
}

#[test]
fn hides_private_and_unexported_parts() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("lib.arcl"),
        "arc 0.2.0\nexport part api {}\npart internal {}\npart _helper {}\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("legacy.arcl"),
        "arc 0.1.0\npart open {}\npart _hidden {}\n",
    )
    .unwrap();
    let sigs = scan(dir.path(), None).unwrap();
    let names: Vec<(&str, &str)> = sigs
        .iter()
        .map(|s| (s.file.as_str(), s.part.as_str()))
        .collect();
    assert_eq!(names, [("legacy.arcl", "open"), ("lib.arcl", "api")]);
}

#[test]
fn prints_part_header_parameters_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("sleeve.arcl"),
        "arc 0.1.0\n\npart plain_sleeve(item_name: text, bore: PositiveLen, mat = \"GX15\") {\n  seal fixed = 2 mm\n  od = bore + 2 * fixed\n}\n",
    )
    .unwrap();
    let sigs = scan(dir.path(), None).unwrap();
    assert_eq!(sigs.len(), 1);
    assert_eq!(
        sigs[0].line,
        "sleeve.arcl::plain_sleeve(item_name: text, bore: PositiveLen, mat = \"GX15\") -> [fixed, od] | 0 checks | 0 joins"
    );
}
