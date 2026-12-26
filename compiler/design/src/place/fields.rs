use arc_solid::Pose;
use arc_syntax::{ExprKind, Join, Path, Span, nearest};

use super::Placer;
use super::spot::Spot;
use crate::eval::Found;
use crate::infer::patterns::mirror_pose;
use crate::infer::ports::facing_to_flip;
use crate::value::{Quantity, Value};
use crate::word::JOINS;

pub(super) const NUMBERS: [&str; 7] = ["at", "across", "lift", "around", "angle", "tilt", "yaw"];
pub(super) const LONG: [i16; 5] = [6, 0, 0, 0, 0];

fn words() -> impl Iterator<Item = &'static str> {
    JOINS.iter().map(|word| word.name)
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct JoinFlags(u8);

impl JoinFlags {
    pub(super) const MESH: u8 = 1 << 0;
    pub(super) const FLUSH: u8 = 1 << 1;
    pub(super) const TANGENT: u8 = 1 << 2;
    pub(super) const NUT: u8 = 1 << 3;
    pub(super) const FLAT_RING: u8 = 1 << 4;
    pub(super) const OPEN: u8 = 1 << 5;

    pub(super) const fn has(self, bit: u8) -> bool {
        (self.0 & bit) != 0
    }

    pub(super) const fn set(&mut self, bit: u8) {
        self.0 |= bit;
    }

    pub(super) const fn clear(&mut self, bit: u8) {
        self.0 &= !bit;
    }
}

#[derive(Clone, Debug)]
pub(super) struct Fields {
    pub(super) lists: [Vec<Quantity>; 7],
    pub(super) centre: Option<(Quantity, Quantity)>,
    pub(super) count: i32,
    pub(super) flip: bool,
    pub(super) overlap: bool,
    pub(super) overlap_mm: Option<f64>,
    pub(super) meets: Vec<String>,
    pub(super) round: Option<(f64, Span)>,
    pub(super) radius: Option<f64>,
    pub(super) mirror: Option<String>,
    pub(super) grid: Option<(usize, usize)>,
    pub(super) step_xy: Option<(f64, f64)>,
    pub(super) step_order: Option<i32>,
    pub(super) flags: JoinFlags,
    pub(super) travel: Option<(Option<f64>, Option<f64>, bool)>,
    pub(super) fit: Option<String>,
    pub(super) facing: Option<String>,
    pub(super) pad: Option<f64>,
    pub(super) carries: Option<String>,
    pub(super) gap: Option<f64>,
    pub(super) axis: Option<String>,
}

impl Fields {
    pub(super) fn loose(&self, face: &Path, host: &Spot) -> bool {
        let [at, across, ..] = &self.lists;
        let flat = face
            .names
            .last()
            .is_some_and(|name| matches!(name.text.as_str(), "start" | "end"));
        if self.centre.is_some()
            || self.flags.has(JoinFlags::MESH)
            || self.radius.is_some()
            || self.grid.is_some()
        {
            return false;
        }
        if flat {
            at.is_empty() && across.is_empty()
        } else {
            at.is_empty() || (host.mirror && across.is_empty())
        }
    }

    pub(super) fn list(&self, index: usize) -> Vec<f64> {
        self.lists
            .get(index)
            .filter(|list| !list.is_empty())
            .map_or_else(|| vec![0.0], |list| list.iter().map(|q| q.base).collect())
    }
}

fn whole_count(value: f64) -> Option<i32> {
    (1..=720).find(|n| (f64::from(*n) - value).abs() < 1e-9)
}

impl Placer<'_, '_> {
    pub(super) fn fields(&self, id: usize, join: &Join) -> Found<Fields> {
        let file = self.engine.scope(id)?.file;
        let mut out = Fields {
            lists: Default::default(),
            centre: None,
            count: 1,
            flip: false,
            overlap: false,
            overlap_mm: None,
            meets: Vec::new(),
            round: None,
            radius: None,
            mirror: None,
            grid: None,
            step_xy: None,
            step_order: None,
            flags: JoinFlags::default(),
            travel: None,
            fit: None,
            facing: None,
            pad: None,
            carries: None,
            gap: None,
            axis: None,
        };
        let mut list_name: Option<&'static str> = None;
        let mut count_span: Option<Span> = None;
        let mut count_list: Option<Span> = None;
        for field in &join.fields {
            let name = field.name.text.as_str();
            let wrong = |needs: &str| {
                self.engine.fail(
                    file,
                    field.value.span,
                    format!("`{name}` needs {needs}"),
                    "check its value and unit",
                )
            };
            if name == "fit" {
                if let ExprKind::Path(path) = &field.value.kind
                    && path.names.len() == 1
                {
                    out.fit = Some(path.text());
                    continue;
                }
                let val = self.engine.eval(id, file, &field.value)?;
                let Some(code) = val.text() else {
                    return wrong("an ISO 286 fit class such as k6 or H7");
                };
                out.fit = Some(code.to_owned());
                continue;
            }
            if name == "travel" {
                let outcome = self.engine.eval_outcome(id, file, &field.value)?;
                match outcome {
                    crate::eval::Outcome::Range {
                        start,
                        end,
                        inclusive,
                    } => {
                        out.travel = Some((start.map(|q| q.base), end.map(|q| q.base), inclusive));
                    }
                    crate::eval::Outcome::Val(Value::Number(q))
                        if q.dims == LONG || q.base == 0.0 =>
                    {
                        out.travel = Some((Some(0.0), Some(q.base), true));
                    }
                    _ => return wrong("a travel range such as 0..150 mm"),
                }
                continue;
            }
            if name == "carries" {
                let text = match &field.value.kind {
                    ExprKind::Path(path) => path.text(),
                    _ => self.engine.eval(id, file, &field.value)?.to_string(),
                };
                out.carries = Some(text);
                continue;
            }
            let value = self.engine.eval(id, file, &field.value)?;
            if name == "around"
                && let Value::Number(q) = &value
                && q.dims == [0; 5]
                && let Some(whole) = whole_count(q.base)
            {
                out.count = whole;
                continue;
            }
            if let Some(index) = NUMBERS.iter().position(|known| *known == name) {
                let dims = if index < 3 { LONG } else { [0, 0, 0, 0, 6] };
                let items = match value {
                    Value::List(items) => {
                        if index < 2 && list_name.is_none() {
                            list_name = Some(if index == 0 { "at" } else { "across" });
                        }
                        items
                    }
                    other => vec![other],
                };
                for item in items {
                    let Value::Number(quantity) = item else {
                        return wrong("a number or a list of numbers");
                    };
                    if quantity.dims != dims && quantity.base.abs() > 0.0 {
                        return wrong(if index < 3 { "a length" } else { "an angle" });
                    }
                    if let Some(list) = out.lists.get_mut(index) {
                        list.push(quantity);
                    }
                }
                continue;
            }
            match (name, &value) {
                ("count", Value::Number(quantity)) => {
                    let Some(whole) = whole_count(quantity.base) else {
                        return wrong("a whole number from 1 to 720, or 0 to leave it out");
                    };
                    if whole > 1 {
                        count_span = Some(field.name.span);
                    }
                    out.count = whole;
                }
                ("count", Value::List(_)) => {
                    count_list = Some(field.name.span);
                    count_span = Some(field.name.span);
                }
                ("centre", Value::List(items)) => {
                    let long = |value: &Value| {
                        let size = value.number()?;
                        let fits = size.dims == LONG || size.base.abs() < 1e-12;
                        fits.then(|| size.clone())
                    };
                    let mut sizes = items.iter().filter_map(long);
                    let (Some(at), Some(across), 2) = (sizes.next(), sizes.next(), items.len())
                    else {
                        return wrong("two lengths, [at, across]");
                    };
                    out.centre = Some((at, across));
                }
                ("round", Value::Number(size)) if size.dims == LONG || size.base == 0.0 => {
                    if size.base < 0.0 {
                        return wrong("a radius of zero or more");
                    }
                    out.round = (size.base > 1e-9).then_some((size.base, field.value.span));
                }
                ("r", Value::Number(size)) if size.dims == LONG || size.base == 0.0 => {
                    if size.base < 0.0 {
                        return wrong("a non-negative radius");
                    }
                    out.radius = Some(size.base);
                }
                ("pad", Value::Number(size)) if size.dims == LONG || size.base == 0.0 => {
                    if size.base < 0.0 {
                        return wrong("a non-negative pad height");
                    }
                    out.pad = Some(size.base);
                }
                ("gap", Value::Number(size)) if size.dims == LONG || size.base == 0.0 => {
                    out.gap = Some(size.base);
                }
                ("mirror", Value::Text(plane)) => {
                    if let Err(msg) = mirror_pose(Pose::default(), plane) {
                        return self.engine.fail(
                            file,
                            field.value.span,
                            msg,
                            "use \"xy\", \"xz\", or \"yz\"",
                        );
                    }
                    out.mirror = Some(plane.clone());
                }
                ("grid", Value::List(items)) => {
                    let nums: Option<Vec<usize>> = items
                        .iter()
                        .map(|v| {
                            let n = v.number()?;
                            whole_count(n.base).and_then(|c| usize::try_from(c).ok())
                        })
                        .collect();
                    match nums.as_deref() {
                        Some([nx, ny]) => out.grid = Some((*nx, *ny)),
                        _ => return wrong("two whole numbers [nx, ny]"),
                    }
                }
                ("step", Value::List(items)) => {
                    let nums: Option<Vec<f64>> = items
                        .iter()
                        .map(|v| {
                            let q = v.number()?;
                            (q.dims == LONG || q.base.abs() < 1e-12).then_some(q.base)
                        })
                        .collect();
                    match nums.as_deref() {
                        Some([sx, sy]) => out.step_xy = Some((*sx, *sy)),
                        _ => return wrong("two lengths [sx, sy]"),
                    }
                }
                ("step", Value::Number(q)) if q.dims == [0; 5] => {
                    let rounded = q.base.round();
                    if (q.base - rounded).abs() > 1e-9 || rounded < 0.0 {
                        return wrong("a non-negative whole step number");
                    }
                    out.step_order = (0..=10_000).find(|n| (f64::from(*n) - rounded).abs() < 1e-9);
                }
                ("facing", Value::Text(dir)) => match facing_to_flip(dir) {
                    Ok(flip) => {
                        out.flip = flip;
                        out.facing = Some(dir.clone());
                    }
                    Err(msg) => {
                        return self.engine.fail(
                            file,
                            field.value.span,
                            msg,
                            "write facing = \"out\" or facing = \"in\"",
                        );
                    }
                },
                ("axis", Value::Text(ax)) => out.axis = Some(ax.clone()),
                ("mesh", Value::Flag(flag)) => {
                    if *flag {
                        out.flags.set(JoinFlags::MESH);
                    } else {
                        out.flags.clear(JoinFlags::MESH);
                    }
                }
                ("flush", Value::Flag(flag)) => {
                    if *flag {
                        out.flags.set(JoinFlags::FLUSH);
                    } else {
                        out.flags.clear(JoinFlags::FLUSH);
                    }
                }
                ("tangent", Value::Flag(flag)) => {
                    if *flag {
                        out.flags.set(JoinFlags::TANGENT);
                    } else {
                        out.flags.clear(JoinFlags::TANGENT);
                    }
                }
                ("nut", Value::Flag(flag)) => {
                    if *flag {
                        out.flags.set(JoinFlags::NUT);
                    } else {
                        out.flags.clear(JoinFlags::NUT);
                    }
                }
                (crate::word::FLAT_RING_JOIN, Value::Flag(flag)) => {
                    if *flag {
                        out.flags.set(JoinFlags::FLAT_RING);
                    } else {
                        out.flags.clear(JoinFlags::FLAT_RING);
                    }
                }
                ("open", Value::Flag(flag)) => {
                    if *flag {
                        out.flags.set(JoinFlags::OPEN);
                    } else {
                        out.flags.clear(JoinFlags::OPEN);
                    }
                }
                ("round", _) => return wrong("a radius, such as 5 mm"),
                ("flip", Value::Flag(flag)) => out.flip = *flag,
                ("overlap", Value::Flag(flag)) => out.overlap = *flag,
                ("overlap", Value::Number(q)) if q.dims == LONG || q.base == 0.0 => {
                    out.overlap_mm = Some(q.base);
                    out.overlap = q.base > 0.0;
                }
                ("overlap", Value::List(items)) if !items.is_empty() => {
                    for item in items {
                        let Value::Thing { path, .. } = item else {
                            return wrong("true, or the things that may share space");
                        };
                        out.meets.push(path.clone());
                    }
                }
                ("centre", _) => return wrong("two lengths, [at, across]"),
                ("count", _) => return wrong("a whole number"),
                ("flip" | "open", _) => return wrong("true or false"),
                ("overlap", _) => {
                    return wrong("true, a length, or a list such as [other] or [pinion, wheel]");
                }
                _ => {
                    let fix = nearest(name, words()).map_or_else(
                        || format!("a join takes {}", words().collect::<Vec<_>>().join(", ")),
                        |near| format!("did you mean `{near}`?"),
                    );
                    let message = format!("a join takes no `{name}`");
                    return self.engine.fail(file, field.name.span, message, fix);
                }
            }
        }
        if let (Some(_), Some(span)) = (list_name, count_span) {
            return self.engine.fail(
                file,
                span,
                "list in `at`/`across` already copies — remove `count`",
                "remove `count`, or use `pitch` with `count` for even spacing",
            );
        }
        if let Some(span) = count_list {
            return self.engine.fail(
                file,
                span,
                "`count` needs a whole number",
                "check its value and unit",
            );
        }
        Ok(out)
    }
}
