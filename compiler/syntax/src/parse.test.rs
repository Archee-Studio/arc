use super::parse;
use crate::ast::{Member, Place};
use crate::report::Source;

#[test]
fn a_part_holds_inputs_children_and_joins() {
    let source = Source::new(
        "t.arcl",
        "arc 0.1.0\nuse std/key\npart rod {\n  in d: length\n  a = cylinder { d = d, length = 2 * d }\n  b = cylinder {\n    d = d\n    length = 5 mm\n  }\n  join a, b\n  join b on a.side { at = 3 mm }\n  check d > 1 mm, \"too thin\"\n}\n",
    );
    let (file, reports) = parse(&source);
    assert!(reports.is_empty(), "{reports:?}");
    assert_eq!(file.uses[0].text, "std/key");
    assert_eq!(file.parts[0].members.len(), 6);
    let Member::Join(join) = &file.parts[0].members[4] else {
        panic!("not a join");
    };
    assert!(matches!(&join.host, Some((Place::On, path)) if path.text() == "a.side"));
}

#[test]
fn one_mistake_does_not_hide_the_next() {
    let source = Source::new(
        "t.arcl",
        "arc 0.1.0\npart rod {\n  lett a = 1\n  b = \n  c = 3\n}\n",
    );
    let (file, reports) = parse(&source);
    assert_eq!(reports.len(), 2, "{reports:?}");
    assert_eq!(reports[0].fix, "did you mean `let`?");
    let names = file.parts[0].members.iter().filter_map(Member::name);
    assert_eq!(names.map(|name| &name.text).collect::<Vec<_>>(), ["b", "c"]);
    assert!(file.parts[0].lost("a"));
}

#[test]
fn another_version_is_refused() {
    let (_, reports) = parse(&Source::new("t.arcl", "arc 0.2\npart a {\n}\n"));
    assert_eq!(reports.len(), 1);
    assert!(
        reports[0]
            .fix
            .contains(concat!("arc ", env!("CARGO_PKG_VERSION")))
    );
}

#[test]
fn dotted_cad_mutation_suggests_cad_sheets() {
    let src = Source::new(
        "t.arcl",
        "arc 0.1.0\npart asm {\n  shaft.cad = { sheet = \"A3\" }\n  housing.base.cad = { sheet = \"A2\" }\n}\n",
    );
    let (_, reports) = parse(&src);
    assert_eq!(reports.len(), 2, "{reports:?}");
    assert!(
        reports[0]
            .fix
            .contains("cad = { sheets = [{ of = \"shaft\", ... }] }"),
        "{reports:?}"
    );
    assert!(
        reports[1]
            .fix
            .contains("cad = { sheets = [{ of = \"housing.base\", ... }] }"),
        "{reports:?}"
    );
}

#[test]
fn list_items_on_their_own_lines_need_no_commas() {
    let src = Source::new(
        "t.arcl",
        "arc 0.1.0\npart a {\n  cad = {\n    sheets = [\n      { of = \"x\", name = \"A\" }\n      { of = \"y\", name = \"B\" },\n      \"c\"\n    ]\n  }\n  n = f(1\n    2)\n}\n",
    );
    let (file, reports) = parse(&src);
    assert!(reports.is_empty(), "{reports:?}");
    assert_eq!(file.parts[0].members.len(), 2);
}

#[test]
fn a_list_missing_its_bracket_still_reports_the_bracket() {
    let (_, reports) = parse(&Source::new(
        "t.arcl",
        "arc 0.1.0\npart a {\n  v = [1, 2\n}\n",
    ));
    assert!(!reports.is_empty(), "{reports:?}");
    assert!(reports[0].message.contains("expected `]`"), "{reports:?}");
}
