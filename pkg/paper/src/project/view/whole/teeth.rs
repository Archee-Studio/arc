use crate::lower::{Node, Quantity, Value};

pub(crate) use crate::ink::figure::Figure;
pub(crate) use crate::layout::rules::standard::default_of;
use crate::project::view::whole::kind::Kind;
use crate::project::view::whole::owed::{Gap, Lack, toothed};
use crate::project::view::whole::{add, text};

type Rows = &'static [(&'static str, &'static str)];

const ROUND: Rows = &[
    ("Module", "module"),
    ("Teeth", "teeth"),
    ("Helix angle", "helix"),
    ("Pressure angle", "pressure_angle"),
    ("Profile shift", "shift"),
    ("Pitch diameter", "pitch_d"),
    ("Tip diameter", "tip_d"),
    ("Root diameter", "root_d"),
    ("Tooth height", "tooth_height"),
    ("Tooth thickness", "tooth_thickness"),
];
const BEVEL: Rows = &[
    ("Module", "module"),
    ("Teeth", "teeth"),
    ("Teeth of the mate", "mate"),
    ("Pressure angle", "pressure_angle"),
    ("Pitch diameter", "pitch_d"),
    ("Pitch cone angle", "cone"),
    ("Tip cone angle", "tip_cone"),
    ("Root cone angle", "root_cone"),
    ("Cone distance", "cone_distance"),
];
const WHEEL: Rows = &[
    ("Module", "module"),
    ("Teeth", "teeth"),
    ("Starts of the worm", "starts"),
    ("Diameter factor", "q"),
    ("Pressure angle", "pressure_angle"),
    ("Profile shift", "shift"),
    ("Pitch diameter", "pitch_d"),
    ("Throat diameter", "throat_d"),
    ("Root diameter", "root_d"),
    ("Centre distance", "centre"),
];
const WORM: Rows = &[
    ("Module", "module"),
    ("Starts", "starts"),
    ("Diameter factor", "q"),
    ("Pressure angle", "pressure_angle"),
    ("Lead angle", "lead_angle"),
    ("Lead", "lead"),
    ("Pitch diameter", "pitch_d"),
    ("Tip diameter", "tip_d"),
    ("Root diameter", "root_d"),
];

const fn rows(kind: Kind) -> Rows {
    match kind {
        Kind::Toothed => ROUND,
        Kind::Bevel => BEVEL,
        Kind::WormWheel => WHEEL,
        Kind::Worm => WORM,
        Kind::Part | Kind::Casting | Kind::Turned | Kind::Group | Kind::Assembly => &[],
    }
}

fn found<'n>(root: &'n Node, seat: &'n Node, name: &str) -> Option<&'n Value> {
    let own = seat.fact(name);
    let shown = |node: &'n Node| {
        node.facts
            .iter()
            .find(|fact| fact.name == name && !fact.hidden)
            .map(|fact| &fact.value)
    };
    own.or_else(|| root.walk().find_map(shown))
}

fn shown(value: &Value, figure: Figure) -> String {
    match value {
        Value::Number(size) if size.dims == Quantity::length(0.0).dims => {
            let base = (size.base * 1000.0).round() / 1000.0;
            let size = Quantity {
                fit: None,
                ..Quantity::length(base)
            };
            figure.value(&Value::Number(size))
        }
        Value::Number(size) if size.angle().is_some() => {
            let turn = (size.base.to_degrees() * 1000.0).round() / 1000.0;
            figure.value(&Value::Number(Quantity::turn(turn.to_radians())))
        }
        other => figure.value(other),
    }
}

fn says(value: &Value, wanted: &str) -> bool {
    match value {
        Value::List(items) => items.iter().any(|item| says(item, wanted)),
        Value::Record(fields) => fields.iter().any(|(_, value)| says(value, wanted)),
        Value::Text(text) => text == wanted,
        _ => false,
    }
}

fn written(root: &Node, seat: &Node, figure: Figure) -> bool {
    let known = |name: &str| found(root, seat, name).map(|value| figure.value(value));
    let wanted = [known("module"), known("teeth").or_else(|| known("starts"))];
    let Some(wanted) = wanted.into_iter().collect::<Option<Vec<_>>>() else {
        return false;
    };
    let holds = |table: &Value| wanted.iter().all(|one| says(table, one));
    match crate::layout::rules::wrap::sheet_hint(root, "tables") {
        Some(Value::List(tables)) => tables.iter().any(holds),
        Some(table) => holds(table),
        None => false,
    }
}

pub(crate) fn fill(root: &mut Node) -> Option<Gap> {
    let (kind, seat) = toothed(root)?;
    let figure = Figure::of(root);
    if written(root, seat, figure) {
        return None;
    }
    let line = |name: &str, value: String| {
        Value::List(vec![Value::Text(name.to_owned()), Value::Text(value)])
    };
    let mut lines = Vec::new();
    let mut lost = Vec::new();
    for (name, fact) in rows(kind) {
        let Some(value) = found(root, seat, fact) else {
            lost.push(*fact);
            continue;
        };
        lines.push(line(name, shown(value, figure)));
        let turn = value.number().filter(|_| *fact == "helix");
        if let Some(turn) = turn.filter(|turn| turn.base.abs() > 1e-9) {
            let hand = if turn.base > 0.0 { "right" } else { "left" };
            lines.push(line("Hand of the helix", hand.to_owned()));
        }
    }
    let has_hand = lines.iter().any(|item| says(item, "Hand of the helix"));
    let hand = (!has_hand)
        .then(|| found(root, seat, "hand").or_else(|| found(root, seat, "helix_hand")))
        .flatten();
    if let Some(value) = hand {
        lines.push(line("Hand of the helix", shown(value, figure)));
    }
    let has_centre = rows(kind).iter().any(|(_, fact)| *fact == "centre");
    let centre = (!has_centre && matches!(kind, Kind::Toothed | Kind::Worm))
        .then(|| {
            ["aw", "working_center", "center_distance", "centre"]
                .into_iter()
                .find_map(|name| found(root, seat, name))
        })
        .flatten();
    if let Some(value) = centre {
        lines.push(line("Centre distance", shown(value, figure)));
    }
    let rack = found(root, seat, "basic_rack")
        .or_else(|| found(root, seat, "tooth_form"))
        .map(|value| shown(value, figure))
        .or_else(|| {
            (kind == Kind::Toothed)
                .then(|| default_of(root, "basic_rack").map(str::to_owned))
                .flatten()
        });
    if let Some(rack) = rack {
        lines.push(line("Basic rack", rack));
    }
    if let Some(grade) = crate::layout::rules::wrap::sheet_hint(root, "accuracy") {
        lines.push(line("Accuracy grade", figure.value(grade)));
    }
    if lines.is_empty() {
        return None;
    }
    let setup = crate::layout::rules::wrap::sheet_hint(root, "teeth").cloned();
    let setup = setup.unwrap_or(Value::Record(Vec::new()));
    let table = [("title", "Tooth data"), ("place", "top right")]
        .map(|(name, usual)| (name.to_owned(), Value::Text(text(&setup, name, usual))));
    let rows = ("rows".to_owned(), Value::List(lines));
    let table = Value::Record(table.into_iter().chain([rows]).collect());
    add(root, "tables", vec![table]);
    let first = lost.first()?;
    Some(Gap::new(
        Lack::Note,
        format!("tooth data without {}", lost.join(", ")),
        format!("give the part the value, such as {first} = ..."),
    ))
}
