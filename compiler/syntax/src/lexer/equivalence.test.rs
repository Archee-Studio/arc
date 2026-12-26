use super::{Source, TokenKind, lex, scan};

#[test]
fn comments_preserve_tokens_offsets_and_reports() {
    let atoms = ["/", "//", "\n", "\r\n", "7 mm", "\"//\"", "\"", "🔩", "x"];
    let mut tested = 0;
    for mut code in 0..atoms.len().pow(4) {
        let mut text = String::new();
        for _ in 0..4 {
            text.push_str(atoms[code % atoms.len()]);
            code /= atoms.len();
        }
        let source = Source::new("fixture.arcl", text);
        let (mut tokens, reports) = lex(&source);
        tokens.retain(|t| t.kind != TokenKind::Comment);
        assert_eq!(
            scan::<false>(&mut super::Reporter::new(&source)),
            (tokens, reports),
            "{source:?}"
        );
        tested += 1;
    }
    assert_eq!(tested, 6561);
}

#[test]
fn numbers_match_always_removing_separators_bit_for_bit() {
    let mut tested = 0;
    for base in ["0", "1", "9_876", "001", "12_3_4", "9007199254740993"] {
        for fraction in ["", ".0", ".1_5", ".9999999999999999"] {
            for exponent in ["", "e0", "E+3", "e-324", "e309", "e-3"] {
                let text = format!("{base}{fraction}{exponent}");
                let expected = text.replace('_', "").parse::<f64>().unwrap();
                let (tokens, reports) = lex(&Source::new("number.arcl", &text));
                assert!(reports.is_empty());
                assert_eq!(tokens.len(), 2, "{text}");
                let TokenKind::Number { value, .. } = tokens[0].kind else {
                    panic!("{text}")
                };
                assert_eq!(tokens[0].span.end, text.len());
                assert_eq!(value.to_bits(), expected.to_bits(), "{text}");
                tested += 1;
            }
        }
    }
    assert_eq!(tested, 144);
}

#[test]
fn iso_fit_class_matches_reference_across_valid_and_invalid_inputs() {
    fn ref_iso_fit(word: &str) -> bool {
        let bytes = word.as_bytes();
        let split = bytes
            .iter()
            .position(|b| !b.is_ascii_alphabetic())
            .unwrap_or(bytes.len());
        if !(1..=2).contains(&split) || split == bytes.len() || bytes.len() - split > 2 {
            return false;
        }
        let (letters, digits) = (&word[..split], &bytes[split..]);
        if !(letters.bytes().all(|b| b.is_ascii_uppercase())
            || letters.bytes().all(|b| b.is_ascii_lowercase()))
        {
            return false;
        }
        let known = matches!(
            letters.to_ascii_lowercase().as_str(),
            "a" | "b"
                | "c"
                | "cd"
                | "d"
                | "e"
                | "ef"
                | "f"
                | "fg"
                | "g"
                | "h"
                | "j"
                | "js"
                | "k"
                | "m"
                | "n"
                | "p"
                | "r"
                | "s"
                | "t"
                | "u"
                | "v"
                | "x"
                | "y"
                | "z"
                | "za"
                | "zb"
                | "zc"
        );
        if !known {
            return false;
        }
        let mut grade = 0_u16;
        for &byte in digits {
            if !byte.is_ascii_digit() {
                return false;
            }
            grade = grade * 10 + u16::from(byte - b'0');
        }
        grade <= 18
    }
    let samples = [
        "", "H", "H7", "h7", "g6", "G6", "Js6", "JS6", "js6", "cd5", "CD18", "CD19", "za0", "ZB12",
        "zc9", "fg4", "EF8", "h00", "h09", "h18", "h19", "h123", "i7", "l7", "o7", "q7", "w7",
        "ab7", "H7a", "7H", "H_", "M10", "đ7", "H7/g6", "a1", "Z18",
    ];
    for sample in samples {
        assert_eq!(
            super::is_iso_fit_class(sample),
            ref_iso_fit(sample),
            "{sample:?}"
        );
    }
}
