use super::keep;

#[test]
fn keep_replaces_the_file_and_leaves_no_part() {
    let dir = std::env::temp_dir().join(format!("arc-keep-{}", std::process::id()));
    let wrote = std::fs::create_dir_all(&dir)
        .and_then(|()| keep(dir.join("a.txt"), b"one"))
        .and_then(|()| keep(dir.join("a.txt"), b"two"));
    let read = std::fs::read(dir.join("a.txt")).unwrap_or_default();
    let left = std::fs::read_dir(&dir).map_or(0, Iterator::count);
    let _gone = std::fs::remove_file(dir.join("a.txt"));
    let _dir = std::fs::remove_dir(&dir);
    assert!(wrote.is_ok());
    assert_eq!(read, b"two");
    assert_eq!(left, 1);
}

#[test]
fn keep_fails_cleanly_into_a_missing_folder() {
    let out = std::env::temp_dir().join("arc-keep-missing-dir/x/a.txt");
    assert!(keep(&out, b"x").is_err());
}
