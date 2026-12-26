use arc_syntax::{ExprKind, Member, Part, Source};

#[derive(Clone, Copy, Debug)]
pub enum Holds {
    Plain(&'static str),
    One(&'static [&'static str]),
    Place,
    Record(&'static [Word]),
}

#[derive(Clone, Copy, Debug)]
pub struct Word {
    pub name: &'static str,
    pub note: &'static str,
    pub holds: Holds,
}

#[derive(Clone, Copy, Debug)]
pub struct Hint {
    pub name: &'static str,
    pub note: &'static str,
    pub words: &'static [Word],
}

#[must_use]
pub const fn word(name: &'static str, holds: Holds, note: &'static str) -> Word {
    Word { name, note, holds }
}

const fn side(name: &'static str, note: &'static str) -> Word {
    word(name, Holds::Plain("length"), note)
}

pub const SIDES: [&str; 6] = ["left", "right", "front", "back", "top", "bottom"];
pub(crate) const FLAT_RING_JOIN: &str = include_str!("ring.txt").trim_ascii();

pub const JOINS: [Word; 38] = [
    side("left", "join: this far from the left side"),
    side("right", "join: this far from the right side"),
    side("front", "join: this far from the front"),
    side("back", "join: this far from the back"),
    side("top", "join: this far below the top"),
    side("bottom", "join: this far above the bottom"),
    word(
        "centred",
        Holds::Plain("flag"),
        "join: true puts it in the middle wherever no distance is given",
    ),
    word(
        "pitch",
        Holds::Plain("length"),
        "join: copies this far apart about the middle; `count` says how many, else two",
    ),
    word(
        "from",
        Holds::Plain("part"),
        "join: the solid or face the distances are measured from",
    ),
    word(
        "at",
        Holds::Plain("length"),
        "join: along the host, from its start",
    ),
    word("across", Holds::Plain("length"), "join: sideways"),
    word("lift", Holds::Plain("length"), "join: away from the face"),
    word(
        "around",
        Holds::Plain("angle"),
        "join: angle round the host axis, or count for an even fastener circle",
    ),
    word(
        "r",
        Holds::Plain("length"),
        "join: fastener-circle radius for `around`",
    ),
    word(
        "mirror",
        Holds::Plain("text"),
        "join: mirror across \"xy\", \"xz\", or \"yz\" plane",
    ),
    word(
        "grid",
        Holds::Plain("list"),
        "join: 2D pattern counts [nx, ny]",
    ),
    word(
        "step",
        Holds::Plain("number"),
        "join: assembly step order N, or [sx, sy] spacing for `grid`",
    ),
    word(
        "mesh",
        Holds::Plain("flag"),
        "join: true places gears at exact center distance m*(z1+z2)/(2*cos(beta))",
    ),
    word(
        "travel",
        Holds::Plain("list"),
        "join: sliding travel range such as 0..150 mm",
    ),
    word(
        "fit",
        Holds::Plain("text"),
        "join: ISO 286 mate fit class such as k6 or H7",
    ),
    word(
        "flush",
        Holds::Plain("flag"),
        "join: true aligns datums flush",
    ),
    word(
        "tangent",
        Holds::Plain("flag"),
        "join: true aligns curved faces tangent",
    ),
    word(
        "facing",
        Holds::Plain("text"),
        "join: semantic orientation \"out\" or \"in\"",
    ),
    word(
        "pad",
        Holds::Plain("length"),
        "join: DFM boss or spotface height",
    ),
    word(
        "carries",
        Holds::Plain("any"),
        "join: mechanical load-path binding",
    ),
    word(
        "gap",
        Holds::Plain("length"),
        "join: axial spacing gap in a stack",
    ),
    word(
        "axis",
        Holds::Plain("text"),
        "join: axis reference path for a stack",
    ),
    word(
        "nut",
        Holds::Plain("flag"),
        "join: add a nut on a through fastener",
    ),
    word(
        FLAT_RING_JOIN,
        Holds::Plain("flag"),
        "join: add a flat ring on a through fastener",
    ),
    word(
        "centre",
        Holds::Plain("list"),
        "join: [at, across] of the point on a flat face that `around` and `count` turn about",
    ),
    word("angle", Holds::Plain("angle"), "join: spin the part itself"),
    word(
        "tilt",
        Holds::Plain("angle"),
        "join: tilt the part about the Y axis",
    ),
    word(
        "yaw",
        Holds::Plain("angle"),
        "join: turn the part about the Z axis",
    ),
    word(
        "count",
        Holds::Plain("number"),
        "join: this many copies, evenly around; 0 leaves the thing out",
    ),
    word(
        "flip",
        Holds::Plain("flag"),
        "join: true turns the part end for end",
    ),
    word(
        "overlap",
        Holds::Plain("flag"),
        "join: a list of things that may share space, true for all, or stack overlap length",
    ),
    word(
        "open",
        Holds::Plain("flag"),
        "join: true says that a hole is meant to break out of the edge of its part",
    ),
    word(
        "round",
        Holds::Plain("length"),
        "join: cast radius in the inner corner where a rib, boss or foot meets a flat face",
    ),
];

pub const WORDS: [(&str, &str); 30] = [
    ("arc 0.1.0", "first line of every file"),
    ("use std/key", "bring in the parts of another file"),
    (
        "part name { ... }",
        "a thing made of solids and other parts",
    ),
    (
        "in d: length",
        "an input; `in d = 20 mm` gives it a default",
    ),
    (
        "given \"customer brief, page 2\"",
        "after a value: a fact from outside, `in load = 3 kN given \"...\"`",
    ),
    (
        "measured \"tachometer on the old machine\"",
        "after a value: a fact somebody measured",
    ),
    (
        "assumed \"one shift for five years\"",
        "after a value: an assumption; `arc verify` lists what rests on it",
    ),
    ("let r = d / 2", "a helper value, hidden from outside"),
    ("join a, b, c", "stack end to end"),
    ("join a on b", "place a on b; `in` sinks it into a face"),
    ("check a > b, \"why\"", "must hold, or verify fails"),
    (
        "rule name { ... }",
        "a rule for any design, in an .arql file",
    ),
    (
        "for p in cylinder",
        "what the rule looks at; `part` and `solid` mean all",
    ),
    ("where p.cut", "only these"),
    ("say \"why\"", "what to print when the rule fails"),
    (
        "change name { ... }",
        "an edit of a .dxf or .dwg somebody else drew, in an .arql file; `check count == 1` says how many it may find",
    ),
    ("set c { d = 55 mm }", "give what was found new values"),
    (
        "move c { by = [5 mm, 0 mm], turn = 90 deg, scale = 2, about = c.at }",
        "in a change: shift, turn or scale; `mirror` and `offset` work as in `copy`",
    ),
    (
        "copy c { by = [5 mm, 0 mm], count = 3 }",
        "in a change: more of the same; `copy c { mirror = \"2A\" }` mirrors it about that line or two places; `copy c { offset = 5 mm, toward = [0 mm, 9 mm] }` draws it again beside itself",
    ),
    (
        "cut c { at = \"2A\", lose = c.hit }",
        "in a change: trim or break at what crosses it, at places, or `along` at lengths from its start; `lose` or `keep` names one piece by a place, `gap = 4 mm` opens it there, with none of them it falls in pieces",
    ),
    (
        "extend c { to = \"2A\" }",
        "in a change: make a line, arc or open polyline reach another object; `end = [5 mm, 0 mm]` picks the end",
    ),
    (
        "corner c { with = \"2A\", round = 5 mm }",
        "in a change: fillet, `round = 0 mm` for a sharp corner, or `chamfer = [3 mm, 15 deg]`; a polyline takes `at` for one corner, or neither for all of them; `trim = false` leaves the sides",
    ),
    (
        "align b",
        "in a change, `for b in balloon`: part numbers in straight rows with even steps, arrows stay on their parts; `into` is the box they stand round",
    ),
    (
        "renumber b { order = \"around\", from = 1 }",
        "in a change, `for b in balloon`: new part numbers round each view, or `order = \"list\"`, or `\"end\"` for parts added later; the parts list and notes follow",
    ),
    (
        "stretch c { by = [20 mm, 0 mm] }",
        "in a change with `touching`: move the ends that lie in the area, with sizes and hatches",
    ),
    (
        "across [[0 mm, 5 mm], [90 mm, 5 mm]]",
        "in a change: only what this path crosses, in order, each with its `hit`; `touching` and `inside` take two corners of a box or an area",
    ),
    ("delete c", "in a change: take it away"),
    (
        "add line { from = [0 mm, 0 mm], to = [5 mm, 0 mm] }",
        "in a change: line, xline, ray, circle, arc, polyline, text or insert",
    ),
    (
        "add xline { at = [0 mm, 20 mm], angle = 0 deg }",
        "in a change: an endless line on a layer that does not print; `from` and `to`, `along = \"2A\"` with `at` or `offset` and `toward`, or `between = [\"2A\", \"2B\"]` halfway; `ray` goes one way; mostly a place does without it",
    ),
    (
        "{ cross = [\"2A\", \"2B\"] }",
        "in a change: a place, wherever one is asked; also { end = \"2A\" }, { middle = \"2A\" }, { centre = \"2A\" }, each with `near` if there are several; { x = P, y = Q }; { front = P, top = Q, mitre = M } is P in the side view and `side` for `top` is P in the top view",
    ),
];

#[must_use]
pub fn about(part: &Part) -> &str {
    match part.member("about") {
        Some(Member::Set(field)) => match &field.value.kind {
            ExprKind::Text(text) => text,
            _ => "",
        },
        _ => "",
    }
}

#[must_use]
pub fn inputs(source: &Source, part: &Part) -> Vec<(String, String)> {
    let words = |span: arc_syntax::Span| source.text.get(span.start..span.end).unwrap_or("");
    let shown = part.members.iter().filter_map(|member| {
        let Member::In(input) = member else {
            return None;
        };
        let name = input.name.text.clone();
        let form = match (&input.kind, &input.value) {
            (_, Some(value)) => format!("{name} = {}", words(value.span)),
            (Some(kind), None) => format!("{name}: {}", kind.text),
            (None, None) => name.clone(),
        };
        Some((name, form))
    });
    shown.collect()
}

#[must_use]
pub fn form(source: &Source, part: &Part) -> String {
    let inputs = inputs(source, part).into_iter().map(|(_, form)| form);
    format!(
        "{} {{ {} }}",
        part.name.text,
        inputs.collect::<Vec<_>>().join(", ")
    )
}
