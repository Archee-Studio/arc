use arc_machine::{Node, Value};

use crate::project::view::open::{EDGE, P2};

pub(crate) fn route(root: &Node) -> Result<Option<Vec<P2>>, String> {
    let Some(value) = root.hint("cad", "section_path") else {
        return Ok(None);
    };
    let wrong = |why: &str| {
        format!(
            "cad.section_path {why}; pass an even list of [along, across] length pairs seen from above, where every second step runs along and the steps between go straight across, e.g. section_path = [[0 mm, 10 mm], [40 mm, 10 mm], [40 mm, -15 mm], [90 mm, -15 mm]]"
        )
    };
    let Value::List(items) = value else {
        return Err(wrong("must be a list of [along, across] pairs"));
    };
    let place = |item: &Value| match item {
        Value::List(pair) => match pair.as_slice() {
            [x, y] => Some(P2::new(x.number()?.base, y.number()?.base)),
            _ => None,
        },
        _ => None,
    };
    let points: Option<Vec<P2>> = items.iter().map(place).collect();
    let points = points
        .filter(|points| points.len() > 1)
        .ok_or_else(|| wrong("needs at least 2 [along, across] length pairs"))?;
    if !points.len().is_multiple_of(2) {
        return Err(wrong(&format!("has {} points, which is odd", points.len())));
    }
    let bad_step = points
        .windows(2)
        .enumerate()
        .find_map(|(index, pair)| match pair {
            [a, b] if index % 2 == 0 => {
                if (a.y - b.y).abs() >= EDGE {
                    Some("has an along-step whose across coordinate changes")
                } else if b.x - a.x <= EDGE {
                    Some("has an along-step that does not increase in along")
                } else {
                    None
                }
            }
            [a, b] if (a.x - b.x).abs() >= EDGE => {
                Some("has an across-step whose along coordinate changes")
            }
            _ => None,
        });
    if let Some(why) = bad_step {
        Err(wrong(why))
    } else {
        Ok(Some(points))
    }
}
