use arc_kernel::solid::{Edge, FeatureKind, Outline, Vertex, compact_kinds};

use super::super::Path;
use super::super::bevel::{self, Bevel};
use super::super::trail::{normalize_tagged, sound_tagged, trail};
use super::{Ease, tidy_tagged};
use crate::lower::value::{Value, Wrong};

#[derive(Clone, Copy, Debug)]
pub(in crate::lower::kind) struct Corner {
    pub(in crate::lower::kind) x: f64,
    pub(in crate::lower::kind) y: f64,
    ease: Ease,
}

pub(in crate::lower::kind::build) fn coordinates(item: &Value) -> Result<Vec<f64>, Wrong> {
    let wrong = || {
        Wrong::new(
            "a corner must be a list of lengths",
            "write it as [10 mm, 20 mm]",
        )
    };
    let Value::List(items) = item else {
        return Err(wrong());
    };
    items
        .iter()
        .map(|item| {
            item.number()
                .filter(|q| q.dims == [6, 0, 0, 0, 0] || (q.base.abs() < 1e-12 && q.dims == [0; 5]))
                .map(|quantity| quantity.base)
                .ok_or_else(wrong)
        })
        .collect()
}

pub(in crate::lower::kind) fn points(items: &[Value]) -> Result<Vec<Corner>, Wrong> {
    if !items.iter().all(spot) {
        return Err(Wrong::new(
            "an outline with a round item is a trail, not a list of corners",
            "",
        ));
    }
    let found = items
        .iter()
        .map(
            |item| match *coordinates(item.field("at").unwrap_or(item))?.as_slice() {
                [x, y] => {
                    let cut = item.field("chamfer");
                    let cut = cut.map_or(Ok(Bevel::NONE), |cut| bevel::read("chamfer", cut))?;
                    let ease = Ease::Cut(cut);
                    Ok(Corner { x, y, ease })
                }
                [x, y, radius] if !matches!(item, Value::Record(_)) => {
                    let ease = Ease::Round(radius);
                    Ok(Corner { x, y, ease })
                }
                _ => Err(Wrong::new(
                    "an outline corner has two lengths and an optional radius",
                    "write it as [10 mm, 20 mm] or [10 mm, 20 mm, 3 mm]",
                )),
            },
        )
        .collect::<Result<Vec<_>, _>>()?;
    if found.len() < 3 {
        return Err(Wrong::new("an outline needs three corners or more", ""));
    }
    Ok(found)
}

pub(in crate::lower::kind) fn area(points: &[Corner]) -> f64 {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(a, b)| a.x.mul_add(b.y, -(b.x * a.y)))
        .sum::<f64>()
        / 2.0
}

#[must_use]
pub(crate) fn spot(item: &Value) -> bool {
    let Value::Record(fields) = item else {
        return matches!(item, Value::List(_));
    };
    let plain = |(name, _): &(String, Value)| matches!(name.as_str(), "at" | "chamfer" | "name");
    item.field("at").is_some()
        && (item.field("chamfer").is_some() || item.field("name").is_some())
        && fields.iter().all(plain)
}

pub(in crate::lower::kind::build) fn spun(
    items: &[Value],
) -> Result<(Outline, Vec<FeatureKind>), Wrong> {
    if !items.iter().all(spot) {
        return corners_tagged(items);
    }
    let points = points(items)?;
    let before = points.iter().cycle().skip(points.len().saturating_sub(1));
    let turned = points.iter().zip(before).map(|(corner, before)| {
        let steep = (corner.x - before.x).abs() < (corner.y - before.y).abs();
        let (vertex, ease) = sharp(corner);
        match ease {
            Ease::Cut(cut) if steep => (vertex, Ease::Cut(cut.turned())),
            _ => (vertex, ease),
        }
    });
    rounded_tagged(&turned.collect::<Vec<_>>())
}

pub(crate) fn corners(items: &[Value]) -> Result<Outline, Wrong> {
    corners_tagged(items).map(|(outline, _)| outline)
}

pub(in crate::lower::kind::build) fn corners_tagged(
    items: &[Value],
) -> Result<(Outline, Vec<FeatureKind>), Wrong> {
    if items.iter().all(spot) {
        let points = points(items)?;
        let (mut outline, mut kinds) =
            rounded_tagged(&points.iter().map(sharp).collect::<Vec<_>>())?;
        normalize_tagged(&mut outline, &mut kinds);
        return Ok((outline, compact_kinds(kinds)));
    }
    let (mut outline, mut kinds) = rounded_tagged(&trail(items, Path::Closed)?)?;
    sound_tagged(&mut outline, &mut kinds)?;
    Ok((outline, compact_kinds(kinds)))
}

pub(crate) fn line(items: &[Value], path: Path) -> Result<Vec<Edge>, Wrong> {
    let open = path == Path::Open;
    let (outline, kinds) = if open {
        rounded_tagged(&trail(items, path)?)?
    } else {
        corners_tagged(items)?
    };
    let count = outline.vertices.len();
    Ok(outline
        .edges_with_kinds(&kinds)
        .take(if open { count.saturating_sub(1) } else { count })
        .collect())
}

const fn sharp(corner: &Corner) -> (Vertex, Ease) {
    let Corner { x, y, ease } = *corner;
    (Vertex { x, y, bulge: 0.0 }, ease)
}

pub(in crate::lower::kind) fn rounded_tagged(
    points: &[(Vertex, Ease)],
) -> Result<(Outline, Vec<FeatureKind>), Wrong> {
    let count = points.len();
    let mut vertices = Vec::new();
    let mut used = vec![0.0_f64; count];
    for (index, (corner, ease)) in points.iter().enumerate() {
        let (Some((before, _)), Some((after, _))) = (
            points.get((index + count - 1) % count),
            points.get((index + 1) % count),
        ) else {
            continue;
        };
        if ease.size() < 0.0 {
            return Err(Wrong::new(
                format!(
                    "the radius or chamfer at corner {} cannot be negative",
                    index + 1
                ),
                "use a zero or positive value",
            ));
        }
        if ease.size() == 0.0 {
            vertices.push((*corner, FeatureKind::Plain));
            continue;
        }
        if before.bulge.abs() + corner.bulge.abs() > 0.0 {
            return Err(Wrong::new(
                format!(
                    "corner {} does not stand between two straight lines",
                    index + 1
                ),
                "leave its radius or chamfer out, or use a line with `fillet` or `round`",
            ));
        }
        let (ax, ay) = (before.x - corner.x, before.y - corner.y);
        let (bx, by) = (after.x - corner.x, after.y - corner.y);
        let (a, b) = (ax.hypot(ay), bx.hypot(by));
        let turn = ax.mul_add(by, -(ay * bx)).atan2(ax.mul_add(bx, ay * by));
        let (back, ahead) = ease.reach(turn);
        let fits = back > 0.0 && ahead > 0.0;
        for (slot, size, reach) in [((index + count - 1) % count, a, back), (index, b, ahead)] {
            if let Some(used) = used.get_mut(slot) {
                *used += reach;
                if !fits || *used > size + 1e-6 {
                    return Err(Wrong::new(
                        format!("the radius or chamfer at corner {} does not fit", index + 1),
                        "use a smaller one or a longer side",
                    ));
                }
            }
        }
        let (bulge, kind) = match ease {
            Ease::Round(_) => (
                (std::f64::consts::PI - turn.abs()) / 4.0,
                FeatureKind::Round,
            ),
            Ease::Cut(_) => (0.0, FeatureKind::Chamfer),
        };
        vertices.push((
            Vertex {
                x: (ax / a).mul_add(back, corner.x),
                y: (ay / a).mul_add(back, corner.y),
                bulge: -turn.signum() * bulge.tan(),
            },
            kind,
        ));
        vertices.push((
            Vertex {
                x: (bx / b).mul_add(ahead, corner.x),
                y: (by / b).mul_add(ahead, corner.y),
                bulge: 0.0,
            },
            FeatureKind::Plain,
        ));
    }
    Ok(tidy_tagged(vertices))
}
