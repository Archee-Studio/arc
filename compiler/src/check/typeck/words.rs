use crate::check::error::CheckError;
use crate::check::near::{listed, meant};
use crate::check::hir::Ty;
use crate::check::say;
use crate::check::typeck::Checker;
use crate::check::typeck::inputs::taught;
use crate::syntax::{Expr, JoinOption, Span};
use arc_kernel::units::Dims;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takes {
    Length,
    Angle,
    Flag,
    Whole,
    Text,
    Other,
}

#[derive(Clone, Copy, Debug)]
pub struct JoinWord {
    pub name: &'static str,
    pub takes: Takes,
    pub wants: &'static str,
    pub does: &'static str,
    pub example: &'static str,
}

const fn word(
    name: &'static str,
    takes: Takes,
    wants: &'static str,
    does: &'static str,
    example: &'static str,
) -> JoinWord {
    JoinWord { name, takes, wants, does, example }
}

const GONE: [(&str, &str); 8] = [
    ("nut", "a nut is a part of its own: `use std.mcad.fasteners.nut.{nut}` and join it"),
    ("washer", "a washer is a part of its own: `use std.mcad.fasteners.washer.{spring_washer}` and join it"),
    ("fit", "a fit belongs to the size: `d: 40 mm @ k6`"),
    ("travel", "a join cannot state a movement yet"),
    ("carries", "what stands on a thing is joined to it"),
    ("pad", "a pad is a shape of its own: join it, and give it a `round`"),
    ("flush", "`left = 0 mm` puts two sides in one plane"),
    ("tangent", "`lift` moves the thing off the face"),
];

const LONG: &str = "a length, or a list of them for one copy each";
const TURN: &str = "an angle";
const FLAG: &str = "true or false";

pub const JOIN_WORDS: [JoinWord; 29] = [
    word("centred", Takes::Flag, FLAG, "in the middle of the face, in every direction no side is given for", "join rib on plate.top { centred = true }"),
    word("left", Takes::Length, LONG, "from the left side of the host to the left side of the thing, or to the middle of a round one", "join pin on plate.top { left = [20 mm, 60 mm], front = 20 mm }"),
    word("right", Takes::Length, LONG, "the same from the right side", "join pin on plate.top { right = 20 mm, front = 20 mm }"),
    word("front", Takes::Length, LONG, "the same from the front", "join pin on plate.top { front = 20 mm, centred = true }"),
    word("back", Takes::Length, LONG, "the same from the back", "join pin on plate.top { back = 20 mm, centred = true }"),
    word("top", Takes::Length, LONG, "the same from the top; `front` and `back` faces take it", "join pin on plate.front { top = 10 mm, left = 20 mm }"),
    word("bottom", Takes::Length, LONG, "the same from the bottom", "join pin on plate.front { bottom = 10 mm, left = 20 mm }"),
    word("from", Takes::Other, "the thing or the face to measure from", "the sides are those of this thing, not of the host", "join pin on rib.top { from = plate, left = 80 mm, front = 40 mm }"),
    word("pitch", Takes::Length, "a length, or [left to right, front to back] on a `top` face", "with `count`: a row with this spacing", "join pin on plate.top { pitch = [25 mm, 0 mm], count = 3, left = 20 mm, front = 20 mm }"),
    word("count", Takes::Whole, "a whole number", "how many: in a row with `pitch`, or in a ring with `r`", "join pin on plate.end { r = 25 mm, count = 3 }"),
    word("lift", Takes::Length, "a length", "off the face, out of the host. After `in` it lifts out too: a smaller number sinks deeper", "join slot in shaft.side { at = 30 mm, lift = 3 mm }"),
    word("at", Takes::Length, LONG, "on `start` and `end`: up or down from the middle. On a round or side face: from its start to the start of the thing", "join ring on shaft { at = 40 mm }"),
    word("across", Takes::Length, LONG, "beside `at`, square to it, from the middle", "join pin on plate.end { at = 10 mm, across = 5 mm }"),
    word("centre", Takes::Length, "two lengths, [at, across]", "the middle of a ring or grid that is not in the middle of the face", "join pin on plate.end { centre = [5 mm, 0 mm], r = 20 mm, count = 3 }"),
    word("r", Takes::Length, "a length", "the radius of a ring", "join pin on plate.end { r = 25 mm, count = 4 }"),
    word("around", Takes::Angle, "an angle, or a list of them for one copy each", "where the first of a ring stands, or where on a round side", "join pin on shaft.side { at = 30 mm, around = 90 deg }"),
    word("grid", Takes::Whole, "two whole numbers, [rows, columns]", "rows and columns, even around the place `centre` names", "join pin on plate.end { grid = [3, 2], step = [18 mm, 9 mm] }"),
    word("step", Takes::Length, "two lengths, [row, column]", "the spacing of `grid`", "join pin on plate.end { grid = [2, 2], step = [30 mm, 9 mm] }"),
    word("mirror", Takes::Text, "\"xy\", \"xz\" or \"yz\"", "a second copy on the other side of that plane of the host", "join pin on plate.end { across = 25 mm, mirror = \"xz\" }"),
    word("angle", Takes::Angle, TURN, "turns the thing about its own axis", "join rib on plate.end { angle = 90 deg }"),
    word("tilt", Takes::Angle, TURN, "leans the thing to the front on a `top` face, and against `across` on `start` and `end`", "join pin on plate.end { tilt = 30 deg, lift = 4 mm }"),
    word("yaw", Takes::Angle, TURN, "leans the thing to the right on a `top` face, and in the direction of `at` on `start` and `end`", "join pin on plate.end { yaw = 30 deg, lift = 4 mm }"),
    word("flip", Takes::Flag, FLAG, "turns the thing end for end. `at` then names where its `end` comes, so it still counts to the low end", "join ring on shaft { at = 40 mm, flip = true }"),
    word("facing", Takes::Text, "\"out\" or \"in\"", "`\"in\"` is `flip = true`", "join ring on shaft { at = 40 mm, facing = \"in\" }"),
    word("gap", Takes::Length, "a length", "in a row, `join a, b`: the space between the first two", "join ring, pin { gap = 2 mm }"),
    word("overlap", Takes::Other, "true, a length, or the things that may share space", "says that two parts are meant to run into each other. In a row a length says how far", "join pin on plate.end { lift = -5 mm, overlap = true }"),
    word("round", Takes::Length, "a radius", "the two are cast in one piece and meet with this round, also on the floor of a cut", "join boss on plate.top { centred = true, round = 3 mm }"),
    word("mesh", Takes::Flag, FLAG, "two gears run in each other: `join wheel on pinion`. It sets the centre distance, or checks it when both already have a place, and puts a tooth in a gap. `around` says on which side", "join wheel on pinion { mesh = true }"),
    word("when", Takes::Flag, FLAG, "with `false` the join and what it places are left out", "join pin on plate.end { when = true }"),
];

impl JoinWord {
    #[must_use]
    pub fn named(name: &str) -> Option<&'static Self> {
        JOIN_WORDS.iter().find(|one| one.name == name)
    }

    #[must_use]
    pub fn told(&self) -> String {
        format!("`{}` of a join is {}, as in `{}`", self.name, self.wants, self.example)
    }

    fn holds(&self, ty: &Ty) -> bool {
        match (self.takes, ty) {
            (_, Ty::Unknown) | (Takes::Other, _) => true,
            (_, Ty::List(inner)) => self.holds(inner),
            (Takes::Length | Takes::Angle | Takes::Whole, Ty::Qty(_) | Ty::U32 | Ty::F64)
            | (Takes::Flag, Ty::Bool)
            | (Takes::Text, Ty::Str) => true,
            _ => false,
        }
    }

    fn dims(&self) -> Option<Dims> {
        match self.takes {
            Takes::Length => Some(Dims::LENGTH),
            Takes::Angle => Some(Dims::ANGLE),
            Takes::Whole => Some(Dims::DIMENSIONLESS),
            Takes::Flag | Takes::Text | Takes::Other => None,
        }
    }
}

#[must_use]
pub fn join_table() -> String {
    let row = |one: &JoinWord| format!("| `{}` | {} | {} | `{}` |\n", one.name, one.wants, one.does, one.example);
    let rows: String = JOIN_WORDS.iter().map(row).collect();
    format!("| Option | Takes | Meaning | Example |\n| --- | --- | --- | --- |\n{rows}")
}

#[must_use]
pub fn no_join_word(name: &str) -> String {
    let names = || JOIN_WORDS.iter().map(|one| one.name);
    if let Some((_, instead)) = GONE.iter().find(|(gone, _)| *gone == name) {
        return format!("a join takes no `{name}`: {instead}");
    }
    let near = meant(name, names());
    let more = if near.is_empty() { format!("; it takes {}", listed(names())) } else { near };
    format!("a join takes no `{name}`{more}")
}

pub(crate) fn join_kind(option: &JoinOption, ty: &Ty) -> Option<CheckError> {
    let word = JoinWord::named(&option.name)?;
    let mut inner = ty;
    while let Ty::List(item) = inner {
        inner = item;
    }
    if !word.holds(ty) {
        let what = if matches!(inner, Ty::Part(_)) { "a part".to_owned() } else { say::kind(inner) };
        return Some(taught(format!("{}; this is {what}", word.told()), option.value.span()));
    }
    match (word.dims(), inner) {
        (Some(want), Ty::Qty(got)) if want != *got && !got.is_dimensionless() => Some(taught(
            format!("`{}` of a join is {}; this is {}", option.name, say::wanted(&Ty::Qty(want)), say::kind(inner)),
            option.value.span(),
        )),
        _ => None,
    }
}

struct Setting {
    names: &'static [(&'static str, &'static str)],
    words: &'static [&'static str],
    path: bool,
    exact: bool,
}

const SETTINGS: [Setting; 12] = [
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
        words: &["front", "back", "top", "left", "right", "bottom", "iso"],
        path: true,
        exact: true,
    },
    Setting {
        names: &[("Cad", "views")],
        words: &[
            "front", "back", "top", "left", "right", "bottom", "section", "section_top",
            "section_front", "section_left", "section_right", "half", "half_left", "half_right",
            "half_top", "iso",
        ],
        path: false,
        exact: true,
    },
    Setting {
        names: &[("Cad", "projection")],
        words: &["first", "third"],
        path: false,
        exact: false,
    },
    Setting {
        names: &[("Cad", "half")],
        words: &["upper", "lower", "left", "right"],
        path: false,
        exact: true,
    },
    Setting {
        names: &[("Cad", "units")],
        words: &["mm", "metric", "in", "inch", "inches"],
        path: false,
        exact: false,
    },
    Setting {
        names: &[("Cad", "numbers")],
        words: &["shelf", "circle"],
        path: false,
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
        let expr = expr?;
        let setting = SETTINGS.iter().find(|one| one.names.contains(&(part, input)))?;
        if !self.is_paper(part) {
            return None;
        }
        if let Expr::List { items, .. } = expr {
            return items.iter().find_map(|item| check_setting(setting, part, input, item));
        }
        check_setting(setting, part, input, expr)
    }
}

fn check_setting(setting: &Setting, part: &str, input: &str, expr: &Expr) -> Option<CheckError> {
    let (word, span) = literal(expr)?;
    let known = setting.words.iter().any(|one| {
        if setting.exact { *one == word } else { one.eq_ignore_ascii_case(word.trim()) }
    });
    let region = input == "language" && word.split_once('-').is_some_and(|(short, _)| setting.words.contains(&short));
    if known || region || (setting.path && word.contains('.')) {
        return None;
    }
    let near = meant(word, setting.words.iter().copied());
    let end = if near.is_empty() { "; " } else { " " };
    let words = listed(setting.words.iter().copied());
    Some(taught(format!("`{input}` of `{part}` cannot be `{word}`{near}{end}it is one of {words}"), span))
}

pub(crate) fn join_setting(option: &str, value: &Expr) -> Option<CheckError> {
    let (word, span) = literal(value)?;
    let words: &[&str] = match option {
        "facing" => &["out", "in"],
        "mirror" => &["xy", "xz", "yz"],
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
