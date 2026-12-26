use super::{mark, said};

#[test]
fn escapes_latex_math_control_marks() {
    assert_eq!(mark('\\'), "\\backslash ");
    assert_eq!(mark('^'), "\\textasciicircum{}");
    assert_eq!(mark('~'), "\\textasciitilde{}");
}

#[test]
fn said_matches_char_by_char_reference() {
    fn ref_said(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for letter in text.chars() {
            match letter {
                '\\' => out.push_str("\\textbackslash{}"),
                '{' | '}' | '$' | '&' | '#' | '_' | '%' => {
                    out.push('\\');
                    out.push(letter);
                }
                '^' => out.push_str("\\textasciicircum{}"),
                '~' => out.push_str("\\textasciitilde{}"),
                '\n' => out.push_str("\\\\\n"),
                '\u{2060}' => {}
                '\u{207b}' => out.push_str("\\textsuperscript{\\textminus}"),
                '\u{207a}' => out.push_str("\\textsuperscript{+}"),
                '\u{2070}' | '\u{2074}'..='\u{2079}' => {
                    let digit = char::from_digit(u32::from(letter) - 0x2070, 10).unwrap_or(letter);
                    out.push_str("\\textsuperscript{");
                    out.push(digit);
                    out.push('}');
                }
                _ => out.push(letter),
            }
        }
        out
    }
    for case in [
        "",
        "plain text 123",
        "Đường kính ngoài Ø25 mm",
        "a\\b{c}$d&e#f_g%h^i~j\nk",
        "x\u{2060}y\u{207b}\u{207a}\u{2070}\u{2074}\u{2079}z\u{2071}\u{2080}",
    ] {
        assert_eq!(said(case), ref_said(case), "{case:?}");
    }
}
