use crate::ast::{ExprKind, Member, Place};
use crate::format::format;
use crate::parse::parse;
use crate::report::Source;

fn ok_parse(text: &str) -> crate::ast::File {
    let source = Source::new("test.arcl", text);
    let (file, reports) = parse(&source);
    assert!(reports.is_empty(), "unexpected reports: {reports:#?}");
    file
}

#[test]
fn parses_stack_chain_and_round_trips_format() {
    let src = "arc 0.1.0\npart asm {\n  stack along shaft.axis from shaft.shoulder {\n    spacer -> bearing -> oil_ring -> gear -> lock_nut\n    gap = 2 mm\n  }\n}\n";
    let file = ok_parse(src);
    let part = &file.parts[0];
    assert_eq!(part.members.len(), 2);
    let Member::Join(anchor) = &part.members[0] else {
        panic!("expected anchor join");
    };
    assert!(matches!(&anchor.host, Some((Place::On, p)) if p.text() == "shaft.shoulder"));
    assert_eq!(anchor.chain.len(), 1);
    assert_eq!(anchor.chain[0].text(), "spacer");
    assert!(anchor.fields.iter().any(|f| f.name.text == "axis"));
    assert!(anchor.fields.iter().any(|f| f.name.text == "gap"));
    let Member::Join(chain) = &part.members[1] else {
        panic!("expected chain join");
    };
    assert_eq!(chain.chain.len(), 5);
    let formatted = format(&Source::new("test.arcl", src));
    let reparsed = ok_parse(&formatted);
    assert_eq!(reparsed.parts[0].members.len(), 2);
}

#[test]
fn parses_batch_pair_and_through_joins() {
    let src = "arc 0.1.0\npart box {\n  join [rib_l, rib_r, boss_a] on wall.back\n  join cover on [wall.bore_l, wall.bore_r] { facing = \"out\" }\n  join bolt through [lid.flange, base.flange] { nut = true, washer = true }\n}\n";
    let file = ok_parse(src);
    let members = &file.parts[0].members;
    assert_eq!(members.len(), 6);
    let Member::Join(through) = &members[5] else {
        panic!("expected through join");
    };
    assert!(matches!(&through.host, Some((Place::Through, p)) if p.text() == "lid.flange"));
    assert_eq!(through.also.len(), 1);
    assert_eq!(through.also[0].text(), "base.flange");
    let formatted = format(&Source::new("test.arcl", src));
    let reparsed = ok_parse(&formatted);
    assert_eq!(reparsed.parts[0].members.len(), 6);
}

#[test]
fn parses_when_conditional_join() {
    let src = "arc 0.1.0\npart asm {\n  in sealed = true\n  when sealed {\n    join seal on shaft.seat { fit = k6 }\n  }\n}\n";
    let file = ok_parse(src);
    let Member::When { members, .. } = &file.parts[0].members[1] else {
        panic!("expected when member");
    };
    let Member::Join(join) = &members[0] else {
        panic!("expected conditional join");
    };
    assert!(join.fields.iter().any(|f| f.name.text == "fit"));
    let formatted = format(&Source::new("test.arcl", src));
    let reparsed = ok_parse(&formatted);
    assert!(matches!(
        &reparsed.parts[0].members[1],
        Member::When { members, .. } if matches!(members.first(), Some(Member::Join(_)))
    ));
}

#[test]
fn parses_default_export_cad_merge_anchor_and_inline_tests() {
    let src = "arc 0.1.0\npart gear {\n  default material = \"GX15-32\"\n  export bore_one = base.bore_one\n  export base.pin_a\n  cad = { scale = 1:2, open = @part.face, views = [\"front\"] }\n  cad += { scale = 1:5, dims = true }\n  test basic {\n    check 1 == 1, \"ok\"\n  }\n}\ntest top_check {\n  check 2 + 2 == 4\n}\n";
    let file = ok_parse(src);
    assert_eq!(file.tests.len(), 1);
    assert_eq!(file.tests[0].name.text, "top_check");
    let part = &file.parts[0];
    assert_eq!(part.defaults.len(), 1);
    assert_eq!(part.defaults[0].name.text, "material");
    assert_eq!(part.exports.len(), 2);
    assert_eq!(part.exports[0].0.text, "bore_one");
    assert_eq!(part.exports[1].0.text, "pin_a");
    assert_eq!(part.tests.len(), 1);
    let Member::Set(cad_field) = part.member("cad").expect("cad member") else {
        panic!("expected cad set");
    };
    let ExprKind::Record { fields, .. } = &cad_field.value.kind else {
        panic!("expected merged record");
    };
    assert!(fields.iter().any(|f| f.name.text == "views"));
    assert!(fields.iter().any(|f| f.name.text == "dims"));
    assert!(fields.iter().any(|f| f.name.text == "open"));
    let open = fields.iter().find(|f| f.name.text == "open").expect("open");
    assert!(matches!(&open.value.kind, ExprKind::Anchor(p) if p.text() == "part.face"));
    let formatted = format(&Source::new("test.arcl", src));
    assert!(formatted.contains("@part.face"));
    assert!(formatted.contains("cad +="));
    let reparsed = ok_parse(&formatted);
    assert_eq!(reparsed.tests.len(), 1);
    assert_eq!(reparsed.parts[0].defaults.len(), 1);
}

#[test]
fn batch_through_join_keeps_also_hosts_for_every_target() {
    let src = "arc 0.1.0\npart asm {\n  join [a, b] through h1, h2\n}\n";
    let file = ok_parse(src);
    let members = &file.parts[0].members;
    assert_eq!(members.len(), 2);
    for member in members {
        let Member::Join(join) = member else {
            panic!("expected join");
        };
        assert_eq!(join.also.len(), 1);
        assert_eq!(join.also[0].text(), "h2");
    }
}

#[test]
fn interp_error_span_handles_multibyte_utf8() {
    let src = "arc 0.1.0\npart p {\n  label = \"Đường kính: {10° + }\"\n}\n";
    let source = Source::new("vn.arcl", src);
    let (_, reports) = parse(&source);
    assert!(!reports.is_empty(), "expected interpolation parse error");
    assert_eq!(reports[0].line, 3);
    assert!(
        reports[0].column >= 24,
        "expected error column near end of interpolation, got {}: {}",
        reports[0].column,
        reports[0].show()
    );
}
