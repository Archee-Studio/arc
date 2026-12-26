use super::{Face, NEW, OLD, Piece, Style, block, read};

#[test]
fn stacked_sides_decode_like_the_text_around_them() {
    let style = Style {
        height: 2.5,
        wide: 1.0,
        lean: 0.0,
        under: false,
        over: false,
        face: Face::Plain,
    };
    let stacks: Vec<(String, String, char)> = block(r"\S\U+00B10.1^\~-0.1;\S\\U+00B1#1\;", style)
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Stack(upper, lower, kind, _) => Some((upper, lower, kind)),
            _ => None,
        })
        .collect();
    assert_eq!(
        stacks,
        vec![
            ("\u{b1}0.1".to_owned(), "\u{a0}-0.1".to_owned(), '^'),
            ("\\U+00B1".to_owned(), "1".to_owned(), '#'),
        ]
    );
}

#[test]
fn codes_of_a_text_are_read() {
    assert_eq!(OLD.chars().count(), NEW.chars().count());
    assert_eq!(read("B¶n vÏ trôc", Face::Old), "Bản vẽ trục");
    let style = Style {
        height: 3.5,
        wide: 1.0,
        lean: 0.0,
        under: false,
        over: false,
        face: Face::Plain,
    };
    let pieces = block(
        "{\\fArial|b0;%%c40}\\H0.7x;\\S+0.1^-0.2;\\PA\\~\\U+1EA3",
        style,
    );
    let shown: Vec<String> = pieces
        .iter()
        .map(|piece| match piece {
            Piece::Run(text, style) => format!("{text}@{}", style.height),
            Piece::Stack(upper, lower, ..) => format!("{upper}|{lower}"),
            Piece::Side(_) => "side".to_owned(),
            Piece::Break => "break".to_owned(),
        })
        .collect();
    assert_eq!(
        shown.join(","),
        "\u{d8}40@3.5,+0.1|-0.2,break,A\u{a0}\u{1ea3}@2.4499999999999997"
    );
}

#[test]
fn ignores_non_finite_height_and_width_overrides() {
    let style = Style {
        height: 2.5,
        wide: 1.0,
        lean: 0.0,
        under: false,
        over: false,
        face: Face::Plain,
    };
    let pieces = block(r"\Hinf;\H1e400;\Winf;\H1e200x;\H1e200x;OK", style);
    let Some(Piece::Run(text, out_style)) = pieces.first() else {
        unreachable!("expected run piece");
    };
    assert_eq!(text, "OK");
    assert!(out_style.height.is_finite() && out_style.height > 0.0);
    assert!(out_style.wide.is_finite() && out_style.wide > 0.0);
}
