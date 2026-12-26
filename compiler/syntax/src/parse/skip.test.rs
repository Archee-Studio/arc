use crate::ast::{ExprKind, File, Member};
use crate::parse::parse;
use crate::report::{Report, Source};

fn read(text: &str) -> (File, Vec<Report>) {
    parse(&Source::new("t.arcl", format!("arc 0.1.0\n{text}")))
}

fn names(file: &File, part: usize) -> Vec<&str> {
    let members = file.parts[part].members.iter();
    members
        .filter_map(Member::name)
        .map(|name| name.text.as_str())
        .collect()
}

#[test]
fn a_broken_field_keeps_the_rest_of_its_record() {
    let (file, reports) = read(
        "part p {\n  a = block {\n    width = \n    height = 2 mm\n    len 3 mm, round = 1 mm\n  }\n  c = 3\n}\n",
    );
    assert_eq!(reports.len(), 2, "{reports:?}");
    assert_eq!(names(&file, 0), ["a", "c"]);
    let Some(Member::Set(field)) = file.parts[0].member("a") else {
        panic!("no a");
    };
    let ExprKind::Record { fields, .. } = &field.value.kind else {
        panic!("no record");
    };
    let held: Vec<_> = fields.iter().map(|field| &field.name.text).collect();
    assert_eq!(held, ["width", "height", "len", "round"]);
}

#[test]
fn an_open_bracket_ends_where_the_next_statement_starts() {
    for open in ["a = [1 mm, 2 mm", "a = block { width = 2 mm", "a = (1 + 2"] {
        let (file, reports) = read(&format!(
            "part p {{\n  {open}\n  join b, c\n  d = 3\n}}\npart q {{\n  e = 1\n}}\n"
        ));
        assert_eq!(reports.len(), 1, "{open}: {reports:?}");
        assert_eq!(names(&file, 0).last(), Some(&"d"), "{open}");
        assert_eq!(names(&file, 1), ["e"], "{open}");
    }
}

#[test]
fn a_part_left_open_does_not_swallow_the_next() {
    let (file, reports) = read("part p {\n  a = 1\n\npart q {\n  e = 1\n}\n");
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(names(&file, 0), ["a"]);
    assert_eq!(names(&file, 1), ["e"]);
}

#[test]
fn a_bad_first_line_is_one_mistake() {
    let source = Source::new("t.arcl", "arc 0.2\nuse std/key\npart p {\n  a = \n}\n");
    let (file, reports) = parse(&source);
    assert_eq!((file.uses.len(), reports.len()), (1, 2), "{reports:?}");
}
