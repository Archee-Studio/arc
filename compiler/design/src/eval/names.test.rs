use super::Engine;
use crate::{Ask, Library, Parsed, eval::Gap};

#[test]
fn cached_members_and_lines_match_source_scans() {
    let text = "arc 0.1.0\r\n// 🔩\r\npart left {\nin d = 1 mm\nlet d = 2 mm\nx = d\n}\npart right {\nlet d = 3 mm\nin y = 1 mm\n}\n";
    let (lib, reports) = Library::open("shaft.arcl", &|name| Some(Parsed::new(name, text)));
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].message, "`d` is given twice in this part");
    assert_eq!(reports[0].line, 5);
    let ask = Ask::default();
    let engine = Engine::new(&lib, &ask);
    for offset in 0..=text.len() + 1 {
        let expected = text.get(..offset).unwrap_or("").matches('\n').count() + 1;
        assert_eq!(engine.source_line(0, offset), expected);
    }
    assert_eq!(engine.source_line(1, 0), 1);
    for index in [0, 1, 0] {
        let scope = engine
            .scope(engine.root((0, index), Gap::Quiet).unwrap())
            .unwrap();
        let part = lib.part((0, index)).unwrap();
        for name in ["d", "x", "y", "missing"] {
            let first = part.member(name);
            assert_eq!(engine.member(&scope, name), first);
            assert_eq!(engine.has(&scope, name), first.is_some());
        }
    }
}

#[test]
fn interner_and_report_set_deduplicate_in_constant_time() {
    let mut interner = super::Interner::default();
    let a = interner.intern("shaft_d");
    let b = interner.intern("length");
    let a2 = interner.intern("shaft_d");
    assert_eq!(a, a2);
    assert_ne!(a, b);
    assert_eq!(interner.resolve(a), Some("shaft_d"));
    assert_eq!(interner.resolve(b), Some("length"));
    assert_eq!(interner.len(), 2);

    let source = arc_syntax::Source::new("dup.arcl", "a = b\nb = a\n");
    let span = arc_syntax::Span { start: 0, end: 1 };
    let r1 = arc_syntax::Report::new(&source, span, "unknown name `b`", "define b");
    let r2 = arc_syntax::Report::new(&source, span, "unknown name `b`", "define b");
    let r3 = arc_syntax::Report::new(&source, span, "unknown name `c`", "define c");
    let mut set = super::ReportSet::default();
    assert!(set.push(r1));
    assert!(!set.push(r2));
    assert!(set.push(r3));
    assert_eq!(set.len(), 2);
    set.truncate(1);
    assert_eq!(set.len(), 1);
    assert!(set.push(arc_syntax::Report::new(
        &source,
        span,
        "unknown name `c`",
        "define c"
    )));
    assert_eq!(set.take().len(), 2);
    assert_eq!(set.len(), 0);
}

#[test]
fn cycle_reports_carry_structured_code_and_chain() {
    let text = "arc 0.1.0\npart ring {\na = b\nb = a\n}\n";
    let (lib, reports) = Library::open("ring.arcl", &|name| Some(Parsed::new(name, text)));
    assert!(reports.is_empty(), "{reports:?}");
    let Err(found) = crate::design_with_memo(&lib, None, &mut crate::PartMemo::temporary()) else {
        panic!("expected cycle error");
    };
    let cycle = found
        .iter()
        .find(|report| report.code == Some("E0304"))
        .unwrap_or_else(|| panic!("{found:?}"));
    assert!(cycle.chain.len() >= 3, "{cycle:?}");
    assert_eq!(cycle.chain.first(), cycle.chain.last());
}
