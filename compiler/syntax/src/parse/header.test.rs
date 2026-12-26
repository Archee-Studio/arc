use crate::report::Source;
use crate::{ArcVersion, parse};

#[test]
fn supported_zero_x_versions_are_recorded() {
    for (raw, want) in [
        ("0.1.0", ArcVersion::new(0, 1, 0)),
        ("0.1.5", ArcVersion::new(0, 1, 5)),
        ("0.2.0", ArcVersion::new(0, 2, 0)),
    ] {
        let source = Source::new("t.arcl", format!("arc {raw}\npart a {{\n}}\n"));
        let (file, reports) = parse(&source);
        assert!(reports.is_empty(), "{raw}: {reports:?}");
        assert_eq!(file.version, Some(want), "{raw}");
    }
}

#[test]
fn newer_versions_report_upgrade_guidance() {
    for raw in ["0.2.1", "0.99.0", "1.0.0"] {
        let source = Source::new("t.arcl", format!("arc {raw}\npart a {{\n}}\n"));
        let (file, reports) = parse(&source);
        assert_eq!(file.version, None, "{raw}");
        assert_eq!(reports.len(), 1, "{raw}: {reports:?}");
        assert!(reports[0].message.contains(raw), "{:?}", reports[0]);
        assert!(reports[0].message.contains("0.2.0"), "{:?}", reports[0]);
        assert!(reports[0].fix.contains("upgrade"), "{:?}", reports[0]);
        assert!(reports[0].fix.contains(raw), "{:?}", reports[0]);
    }
}

#[test]
fn older_unsupported_versions_are_refused() {
    let (file, reports) = parse(&Source::new("t.arcl", "arc 0.0.1\npart a {\n}\n"));
    assert_eq!(file.version, None);
    assert_eq!(reports.len(), 1);
    assert!(reports[0].message.contains("0.0.1"), "{:?}", reports[0]);
    assert!(reports[0].message.contains("0.1.0"), "{:?}", reports[0]);
}

#[test]
fn parses_selective_and_aliased_use_statements() {
    let source = Source::new(
        "t.arcl",
        "arc 0.1.0\nuse std/gear\nuse std/gear { helical, spur, }\nuse std/bearing as brg\npart a {}\n",
    );
    let (file, reports) = parse(&source);
    assert!(reports.is_empty(), "{reports:?}");
    assert_eq!(file.uses.len(), 3);
    assert_eq!(file.uses[0].text, "std/gear");
    assert!(file.uses[0].items.is_none());
    assert!(file.uses[0].alias.is_none());

    assert_eq!(file.uses[1].text, "std/gear");
    let items: Vec<&str> = file.uses[1]
        .items
        .as_ref()
        .unwrap()
        .iter()
        .map(|name| name.text.as_str())
        .collect();
    assert_eq!(items, ["helical", "spur"]);
    assert!(file.uses[1].alias.is_none());

    assert_eq!(file.uses[2].text, "std/bearing");
    assert!(file.uses[2].items.is_none());
    assert_eq!(file.uses[2].alias.as_ref().unwrap().text, "brg");
}

#[test]
fn rejects_empty_selective_import_and_mixed_alias() {
    let (_, empty) = parse(&Source::new("t.arcl", "arc 0.1.0\nuse std/gear {}\n"));
    assert_eq!(empty.len(), 1, "{empty:?}");
    assert!(empty[0].message.contains("empty import"));

    let (_, mixed) = parse(&Source::new(
        "t.arcl",
        "arc 0.1.0\nuse std/gear { spur } as g\n",
    ));
    assert_eq!(mixed.len(), 1, "{mixed:?}");
    assert!(mixed[0].message.contains("cannot combine"));
}

#[test]
fn parses_export_part_and_qualified_record() {
    let source = Source::new(
        "t.arcl",
        "arc 0.2.0\nuse std/gear as g\nexport part pub_box {\n  a = g.helical { z = 20 }\n}\npart priv_box {}\n",
    );
    let (file, reports) = parse(&source);
    assert!(reports.is_empty(), "{reports:?}");
    assert_eq!(file.parts.len(), 2);
    assert!(file.parts[0].exported);
    assert!(!file.parts[1].exported);
    let crate::ast::Member::Set(field) = &file.parts[0].members[0] else {
        panic!("expected set member");
    };
    let crate::ast::ExprKind::Record { of: Some(of), .. } = &field.value.kind else {
        panic!("expected qualified record, got {:?}", field.value.kind);
    };
    assert_eq!(of.text, "g.helical");
}
