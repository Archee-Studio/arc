use crate::check::error::CheckError;
use crate::check::near::{listed, meant};
use crate::check::typeck::Checker;
use crate::check::typeck::inputs::taught;
use crate::eval::{classes, is_class};
use crate::syntax::{Expr, Span};

struct Setting {
    names: &'static [(&'static str, &'static str)],
    words: &'static [&'static str],
    path: bool,
    exact: bool,
}

const SETTINGS: [Setting; 7] = [
    Setting {
        names: &[("Paper", "size"), ("View", "paper"), ("Cad", "sheet")],
        words: &["A4", "A3", "A2", "A1", "A0", "2A0", "ANSI A", "ANSI B", "ANSI C", "ANSI D", "ANSI E"],
        path: false,
        exact: true,
    },
    Setting {
        names: &[("Paper", "standard"), ("Cad", "standard")],
        words: &["ISO", "DIN", "TCVN", "GOST", "ASME", "JIS", "GB", "GB/T", "BS", "KS", "IS", "NF", "ANSI"],
        path: true,
        exact: false,
    },
    Setting {
        names: &[("Paper", "language"), ("Cad", "language")],
        words: &["en", "vi"],
        path: false,
        exact: false,
    },
    Setting {
        names: &[("View", "from")],
        words: &["front", "top", "left", "right", "bottom", "iso"],
        path: true,
        exact: true,
    },
    Setting {
        names: &[("Mark", "tolerance")],
        words: &[
            "straightness", "flatness", "roundness", "cylindricity", "line profile", "surface profile",
            "parallelism", "perpendicularity", "angularity", "position", "concentricity", "symmetry",
            "run-out", "total run-out",
        ],
        path: false,
        exact: true,
    },
    Setting {
        names: &[("Mark", "side")],
        words: &["left", "right", "above", "below", "top", "bottom"],
        path: false,
        exact: true,
    },
    Setting {
        names: &[("Table", "place")],
        words: &["top right", "top left", "bottom left", "above title", "beside title"],
        path: false,
        exact: true,
    },
];

fn literal(expr: &Expr) -> Option<(&str, Span)> {
    match expr {
        Expr::Paren { inner, .. } => literal(inner),
        Expr::Str { value, span } if !value.is_empty() && !value.contains('$') => Some((value, *span)),
        Expr::RawStr { value, span } if !value.is_empty() => Some((value, *span)),
        _ => None,
    }
}

impl Checker<'_> {
    fn is_paper(&self, part: &str) -> bool {
        self.program.is_some_and(|program| {
            let home = program.find_part(0, part).map(|(home, _)| home);
            home.and_then(|home| program.paths.get(home)).is_some_and(|path| path.starts_with("std/paper"))
        })
    }

    pub(crate) fn setting(&self, part: &str, input: &str, expr: Option<&Expr>) -> Option<CheckError> {
        let (word, span) = literal(expr?)?;
        let setting = SETTINGS.iter().find(|one| one.names.contains(&(part, input)))?;
        let known = setting.words.iter().any(|one| {
            if setting.exact { *one == word } else { one.eq_ignore_ascii_case(word.trim()) }
        });
        let region = input == "language" && word.split_once('-').is_some_and(|(short, _)| setting.words.contains(&short));
        if known || region || (setting.path && word.contains('.')) || !self.is_paper(part) {
            return None;
        }
        let near = meant(word, setting.words.iter().copied());
        let end = if near.is_empty() { "; " } else { " " };
        let words = listed(setting.words.iter().copied());
        Some(taught(format!("`{input}` of `{part}` cannot be `{word}`{near}{end}it is one of {words}"), span))
    }
}

pub(crate) fn join_setting(option: &str, value: &Expr) -> Option<CheckError> {
    let (word, span) = literal(value)?;
    let words: &[&str] = match option {
        "facing" => &["out", "in"],
        "mirror" => &["xy", "xz", "yz"],
        "fit" if !word.split('/').all(is_class) => {
            return Some(taught(format!("ISO 286 has no fit class `{word}`; it knows {}", classes()), span));
        }
        _ => return None,
    };
    if words.contains(&word) {
        return None;
    }
    let near = meant(word, words.iter().copied());
    let end = if near.is_empty() { "; " } else { " " };
    Some(taught(
        format!("`{option}` of a join cannot be `{word}`{near}{end}it is one of {}", listed(words.iter().copied())),
        span,
    ))
}
