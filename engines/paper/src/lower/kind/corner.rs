use arc_kernel::solid::{Point, Pose, V3};

use super::Raw;
use super::bevel::Bevel;
use super::build::{Ease, Sizes, eased, flat, pushed, rounded_tagged};
use crate::lower::value::{Value, Wrong};

const FORM: &str = "name the two sides that meet there, such as \"front left\"";
const ALL_CORNERS: [&str; 4] = ["front left", "front right", "back left", "back right"];
const TOP_CORNERS: [&str; 4] = ["top front", "top back", "top left", "top right"];
const BOTTOM_CORNERS: [&str; 4] = ["bottom front", "bottom back", "bottom left", "bottom right"];
const AXES: [V3; 3] = [V3::X, V3::Y, V3::Z];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Left,
    Right,
    Front,
    Back,
    Bottom,
    Top,
}

const WAYS: [Way; 6] = [
    Way::Front,
    Way::Back,
    Way::Left,
    Way::Right,
    Way::Top,
    Way::Bottom,
];

impl Way {
    fn named(name: &str) -> Option<Self> {
        WAYS.into_iter().find(|way| way.name() == name)
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Front => "front",
            Self::Back => "back",
            Self::Bottom => "bottom",
            Self::Top => "top",
        }
    }

    const fn axis(self) -> usize {
        match self {
            Self::Left | Self::Right => 0,
            Self::Front | Self::Back => 1,
            Self::Bottom | Self::Top => 2,
        }
    }

    const fn high(self) -> bool {
        matches!(self, Self::Right | Self::Back | Self::Top)
    }

    fn out(self) -> V3 {
        let way = AXES.get(self.axis()).copied().unwrap_or_default();
        if self.high() { way } else { -way }
    }

    fn pose(self) -> Pose {
        let across = match self {
            Self::Right => V3::Y,
            Self::Left => -V3::Y,
            Self::Back => -V3::X,
            Self::Front | Self::Top | Self::Bottom => V3::X,
        };
        Pose::new(V3::default(), self.out(), across)
    }
}

fn expand_corner_shorthand(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "all" | "upright" => Some(&ALL_CORNERS),
        "top" => Some(&TOP_CORNERS),
        "bottom" => Some(&BOTTOM_CORNERS),
        _ => None,
    }
}

fn named(value: &Value) -> Result<[Way; 2], Wrong> {
    let text = value.text().unwrap_or("");
    let ways: Option<Vec<Way>> = text.split_whitespace().map(Way::named).collect();
    match ways.as_deref() {
        Some([one, two]) if one.axis() != two.axis() => Ok([*one, *two]),
        _ => Err(Wrong::new(
            format!("\"{text}\" is not an edge of a block"),
            FORM,
        )),
    }
}

pub(super) fn cornered(sizes: &Sizes<'_>) -> Result<Vec<Raw>, Wrong> {
    let size = |name: &str| sizes.length(name).unwrap_or(0.0);
    let ease = eased(sizes)?;
    if matches!(ease, Ease::Round(radius) if radius <= 0.0) {
        return Err(Wrong::new(
            "`corners` names edges, but no radius or chamfer is given",
            "add round = 10 mm or chamfer = 10 mm",
        ));
    }
    let mut expanded = Vec::new();
    for item in sizes.list("corners") {
        if let Some(shorthand) = item.text().and_then(expand_corner_shorthand) {
            for name in shorthand {
                expanded.push(named(&Value::Text((*name).to_owned()))?);
            }
        } else {
            expanded.push(named(item)?);
        }
    }
    let names = expanded;
    let along = |pair: &[Way; 2]| 3usize.saturating_sub(pair.iter().map(|way| way.axis()).sum());
    let Some(axis) = names.first().map(along) else {
        return Err(Wrong::new("`corners` is empty", FORM));
    };
    if names.iter().any(|pair| along(pair) != axis) {
        return Err(Wrong::new(
            "these corners run in different directions",
            "shape edges of one direction in one block, and the others in a second block",
        ));
    }
    let shaped = ["start_round", "end_round"]
        .iter()
        .any(|name| size(name) > 0.0)
        || sizes.bevel("start_chamfer")? != Bevel::NONE
        || sizes.bevel("end_chamfer")? != Bevel::NONE;
    if axis != 0 && shaped {
        return Err(Wrong::new(
            "a block cannot have these `corners` and a shaped start or end together",
            "leave the start and end as they are",
        ));
    }
    let (long, wide, high) = (size("length"), size("width"), size("height"));
    let (low, top) = (
        V3::new(0.0, -wide / 2.0, -high / 2.0),
        V3::new(long, wide / 2.0, high / 2.0),
    );
    let seen = WAYS
        .into_iter()
        .find(|way| way.axis() == axis && way.high());
    let turn = seen.unwrap_or(Way::Right).pose();
    let (a, b) = (turn.undo(low), turn.undo(top));
    let corners: [Point; 4] = [
        (a.y.min(b.y), a.z.min(b.z)),
        (a.y.max(b.y), a.z.min(b.z)),
        (a.y.max(b.y), a.z.max(b.z)),
        (a.y.min(b.y), a.z.max(b.z)),
    ];
    let middle = (f64::midpoint(a.y, b.y), f64::midpoint(a.z, b.z));
    let points = corners.map(|(y, z)| {
        let spot = turn.apply(V3::new(a.x, y, z)) - low.mix(top, 0.5);
        let here = |pair: &[Way; 2]| pair.iter().all(|way| way.out().dot(spot) > 0.0);
        let own = names.iter().find(|pair| here(pair));
        let own = own.map_or(Ease::Round(0.0), |[first, _]| match ease {
            Ease::Cut(cut) => {
                let side = turn.unturn(first.out());
                let level = side.y.abs() > 0.5;
                let rising = (y > middle.0) == (z > middle.1);
                Ease::Cut(if level == rising { cut } else { cut.turned() })
            }
            round => round,
        });
        (flat(y, z), own)
    });
    let raws = pushed(sizes, rounded_tagged(&points)?, (b.x - a.x).abs())?;
    let seat = turn.then(&Pose::shift(V3::X * a.x.min(b.x)));
    Ok(raws
        .into_iter()
        .map(|raw| Raw {
            pose: seat.then(&raw.pose),
            ..raw
        })
        .collect())
}
