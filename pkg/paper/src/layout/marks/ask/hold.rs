use crate::lower::{Node, Value};

use crate::layout::marks::ask::{Hold, Look, Steer, Told};

fn strip_instances(path: &str) -> String {
    path.split('.')
        .map(|seg| seg.split('#').next().unwrap_or(seg))
        .collect::<Vec<_>>()
        .join(".")
}

pub(crate) fn diameter_label(
    root: &Node,
    home: &str,
    name: &str,
    diameter: f64,
    count: usize,
) -> Option<String> {
    let local = if home.is_empty() {
        name.to_owned()
    } else {
        format!("{home}.{name}")
    };
    let node = root
        .find(&strip_instances(&local))
        .or_else(|| root.find(&strip_instances(name)))?;
    let prefix = crate::layout::marks::measure::times(count);
    let written = crate::layout::marks::say::Written::new(root);
    let nominal = written.length(diameter);
    if let Some(tol) = node
        .hint("cad", "tolerances")
        .and_then(|record| record.field("d"))
    {
        if let Some(fit) = tol.text() {
            return Some(
                match crate::layout::rules::limit::spelled(diameter, (fit, node.cut)) {
                    Ok(spelled) => format!("{prefix}\u{2300}{nominal} {spelled}"),
                    Err(_) => format!("{prefix}\u{2300}{nominal} {fit}"),
                },
            );
        }
        let bound = crate::layout::marks::limit::bound(tol)?;
        return Some(format!("{prefix}\u{2300}{nominal}{bound}"));
    }
    let limits = node
        .hint("cad", "limits")
        .or_else(|| root.hint("cad", "limits"))
        .and_then(Value::flag)
        .unwrap_or(false);
    let fit = node
        .fact("d")
        .and_then(Value::number)
        .and_then(|q| q.fit.as_deref())?;
    if !limits {
        return None;
    }
    match crate::layout::rules::limit::spelled(diameter, (fit, node.cut)) {
        Ok(spelled) => Some(format!("{prefix}\u{2300}{nominal} {spelled}")),
        Err(_) => Some(format!("{prefix}\u{2300}{nominal} {fit}")),
    }
}

pub(crate) fn hold(value: &Value) -> Told<Hold> {
    let text = |name: &str| value.field(name).and_then(Value::text);
    let number = |value: Option<&Value>| value.and_then(Value::number).map(|q| q.base);
    let steer = Steer::read(value)?;
    let look = match text("form") {
        None => None,
        Some("leader") => Some(Look::Leader),
        Some("centre") => Some(Look::Centre),
        Some("across") => Some(Look::Across),
        Some("jogged") => Some(Look::Jogged),
        Some(other) => {
            return Err(format!(
                "form is \"leader\", \"centre\", \"across\" or \"jogged\", not `{other}`"
            ));
        }
    };
    let inside = match text("write") {
        None => None,
        Some("inside") => Some(true),
        Some("outside") => Some(false),
        Some(other) => {
            return Err(format!("write is \"inside\" or \"outside\", not `{other}`"));
        }
    };
    let row = match number(value.field("row")) {
        None => None,
        Some(row) => Some(
            (1..=20_u8)
                .find(|known| (f64::from(*known) - row).abs() < 1e-9)
                .map(usize::from)
                .ok_or("row is 1, 2, 3 and so on, counted from the part")?,
        ),
    };
    let shift = value.field("shift");
    let by = |name: &str| number(shift.and_then(|shift| shift.field(name))).unwrap_or(0.0);
    let say = text("say");
    if say.is_some_and(|say| !say.contains("<>")) {
        return Err(
            "say must hold <>, where Arc writes the measured size, such as \"(<>)\"".to_owned(),
        );
    }
    Ok(Hold {
        asked: true,
        side: steer.side,
        row,
        toward: number(value.field("toward")),
        through: None,
        inside,
        look,
        shift: (by("along"), by("away")),
        say: say.map(str::to_owned),
        ordinate: value.field("ordinate").is_some(),
        layer: steer.layer,
    })
}
