use super::*;
#[test]
fn changed_medium_cannot_hide_behind_identical_rendering() {
    let old = Value::Record(vec![("oil".into(), Value::Record(vec![]))]);
    let medium = |kind: &str| {
        Value::Record(vec![(
            "medium".into(),
            Value::List(vec![Value::Record(vec![(
                "kind".into(),
                Value::Text(kind.into()),
            )])]),
        )])
    };
    assert!(same_hint(&old, &medium("oil")));
    assert!(!same_hint(&old, &medium("water")));
}

#[test]
fn stale_second_file_rolls_back_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let changes = ["a", "b"].map(|name| Change {
        path: dir.path().join(name),
        old: "old".into(),
        new: "new".into(),
    });
    fs::write(&changes[0].path, "old").unwrap();
    fs::write(&changes[1].path, "foreign").unwrap();
    assert!(commit(&changes).is_err());
    assert_eq!(fs::read_to_string(&changes[0].path).unwrap(), "old");
    assert_eq!(fs::read_to_string(&changes[1].path).unwrap(), "foreign");
}
