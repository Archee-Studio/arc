use super::*;
use arc_syntax::Source;

#[test]
fn reports_follow_utf16_even_after_astral_characters() {
    let source = Source::new("part.arcl", "abc\r\n🥽é🔩x\r\n");
    let lines = Lines::new(&source.text);
    for (start, c) in source.text.char_indices().filter(|(_, c)| !c.is_control()) {
        let span = Span {
            start,
            end: start + c.len_utf8(),
        };
        let report = Report::new(&source, span, "", "");
        assert_eq!(reported(&report), lines.range(span));
    }
    let end = source.text.len();
    let eof = Report::new(&source, Span { start: end, end }, "", "");
    assert_eq!(
        reported(&eof),
        Range::new(Position::new(2, 0), Position::new(2, 0))
    );
}
