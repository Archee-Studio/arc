use std::collections::BTreeMap;

use super::helpers::{facing_to_flip, mirror_pose};
use crate::lower::value::{Quantity, Value};
use arc_kernel::solid::Pose;

use crate::lower::text::nearest;
use super::spot::Spot;
use super::types::{Found, Wrong};

pub(super) const NUMBERS: [&str; 7] = ["at", "across", "lift", "around", "angle", "tilt", "yaw"];
pub(super) const LONG: [i16; 5] = [6, 0, 0, 0, 0];

const JOIN_WORDS: [&str; 37] = [
    "left", "right", "front", "back", "top", "bottom", "centred", "pitch", "from", "at",
    "across", "lift", "around", "r", "mirror", "grid", "step", "mesh", "travel", "fit",
    "flush", "tangent", "facing", "pad", "carries", "gap", "axis", "nut", "washer", "centre",
    "angle", "tilt", "yaw", "count", "flip", "overlap", "round",
];

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct JoinFlags(u8);

impl JoinFlags {
    pub(super) const MESH: u8 = 1 << 0;
    pub(super) const FLUSH: u8 = 1 << 1;
    pub(super) const TANGENT: u8 = 1 << 2;
    pub(super) const NUT: u8 = 1 << 3;
    pub(super) const WASHER: u8 = 1 << 4;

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
    pub(super) round: Option<f64>,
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

impl Default for Fields {
    fn default() -> Self {
        Self {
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
        }
    }
}

impl Fields {
    pub(super) fn loose(&self, face: &[String], host: &Spot) -> bool {
        let [at, across, ..] = &self.lists;
        let flat = face
            .last()
            .is_some_and(|name| matches!(name.as_str(), "start" | "end"));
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

fn bad(name: &str, needs: &str) -> Wrong {
    Wrong::new(format!("`{name}` needs {needs}"), "check its value and unit")
}

fn qualify(scope_path: &str, raw: &str) -> String {
    let whole = raw
        .strip_prefix(scope_path)
        .is_some_and(|rest| rest.starts_with('.'));
    if whole || scope_path.is_empty() {
        raw.to_owned()
    } else {
        format!("{scope_path}.{raw}")
    }
}

fn parse_overlap(scope_path: &str, value: &Value, out: &mut Fields) -> Found<()> {
    match value {
        Value::Flag(flag) => out.overlap = *flag,
        Value::Number(q) if q.dims == LONG || q.base == 0.0 => {
            out.overlap_mm = Some(q.base);
            out.overlap = q.base > 0.0;
        }
        Value::Text(text) if text == "true" => out.overlap = true,
        Value::Text(text) if text == "false" => out.overlap = false,
        Value::Text(text) => out.meets.push(qualify(scope_path, text)),
        Value::List(items) if !items.is_empty() => {
            for item in items {
                match item {
                    Value::Text(text) => out.meets.push(qualify(scope_path, text)),
                    _ => return Err(bad("overlap", "true, or the things that may share space")),
                }
            }
        }
        _ => {
            return Err(bad(
                "overlap",
                "true, a length, or a list such as [other] or [pinion, wheel]",
            ));
        }
    }
    Ok(())
}

fn parse_flag_bit(out: &mut Fields, bit: u8, flag: bool) {
    if flag {
        out.flags.set(bit);
    } else {
        out.flags.clear(bit);
    }
}

fn parse_option(scope_path: &str, name: &str, value: &Value, out: &mut Fields) -> Found<()> {
    match (name, value) {
        ("count", Value::Number(quantity)) => {
            let Some(whole) = whole_count(quantity.base) else {
                return Err(bad(
                    "count",
                    "a whole number from 1 to 720, or 0 to leave it out",
                ));
            };
            out.count = whole;
        }
        ("count", Value::List(_)) => return Err(bad("count", "a whole number")),
        ("centre", Value::List(items)) => {
            let long = |item: &Value| {
                let size = item.number()?;
                let fits = size.dims == LONG || size.base.abs() < 1e-12;
                fits.then(|| size.clone())
            };
            let mut sizes = items.iter().filter_map(long);
            let (Some(at), Some(across), 2) = (sizes.next(), sizes.next(), items.len()) else {
                return Err(bad("centre", "two lengths, [at, across]"));
            };
            out.centre = Some((at, across));
        }
        ("round", Value::Number(size)) if size.dims == LONG || size.base == 0.0 => {
            if size.base < 0.0 {
                return Err(bad("round", "a radius of zero or more"));
            }
            out.round = (size.base > 1e-9).then_some(size.base);
        }
        ("r", Value::Number(size)) if size.dims == LONG || size.base == 0.0 => {
            if size.base < 0.0 {
                return Err(bad("r", "a non-negative radius"));
            }
            out.radius = Some(size.base);
        }
        ("pad", Value::Number(size)) if size.dims == LONG || size.base == 0.0 => {
            if size.base < 0.0 {
                return Err(bad("pad", "a non-negative pad height"));
            }
            out.pad = Some(size.base);
        }
        ("gap", Value::Number(size)) if size.dims == LONG || size.base == 0.0 => {
            out.gap = Some(size.base);
        }
        ("mirror", Value::Text(plane)) => {
            mirror_pose(Pose::default(), plane)
                .map_err(|msg| Wrong::new(msg, "use \"xy\", \"xz\", or \"yz\""))?;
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
                _ => return Err(bad("grid", "two whole numbers [nx, ny]")),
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
                _ => return Err(bad("step", "two lengths [sx, sy]")),
            }
        }
        ("step", Value::Number(q)) if q.dims == [0; 5] => {
            let rounded = q.base.round();
            if (q.base - rounded).abs() > 1e-9 || rounded < 0.0 {
                return Err(bad("step", "a non-negative whole step number"));
            }
            out.step_order = (0..=10_000).find(|n| (f64::from(*n) - rounded).abs() < 1e-9);
        }
        ("facing", Value::Text(dir)) => {
            let flip = facing_to_flip(dir)
                .map_err(|msg| Wrong::new(msg, "write facing = \"out\" or facing = \"in\""))?;
            out.flip = flip;
            out.facing = Some(dir.clone());
        }
        ("axis", Value::Text(ax)) => out.axis = Some(ax.clone()),
        ("mesh", Value::Flag(flag)) => parse_flag_bit(out, JoinFlags::MESH, *flag),
        ("flush", Value::Flag(flag)) => parse_flag_bit(out, JoinFlags::FLUSH, *flag),
        ("tangent", Value::Flag(flag)) => parse_flag_bit(out, JoinFlags::TANGENT, *flag),
        ("nut", Value::Flag(flag)) => parse_flag_bit(out, JoinFlags::NUT, *flag),
        ("washer", Value::Flag(flag)) => parse_flag_bit(out, JoinFlags::WASHER, *flag),
        ("round", _) => return Err(bad("round", "a radius, such as 5 mm")),
        ("flip", Value::Flag(flag)) => out.flip = *flag,
        ("overlap", _) => parse_overlap(scope_path, value, out)?,
        ("centre", _) => return Err(bad("centre", "two lengths, [at, across]")),
        ("count", _) => return Err(bad("count", "a whole number")),
        ("flip", _) => return Err(bad("flip", "true or false")),
        _ => {
            let fix = nearest(name, JOIN_WORDS).map_or_else(
                || format!("a join takes {}", JOIN_WORDS.join(", ")),
                |near| format!("did you mean `{near}`?"),
            );
            return Err(Wrong::new(format!("a join takes no `{name}`"), fix));
        }
    }
    Ok(())
}

pub(super) fn parse_fields(scope_path: &str, options: &BTreeMap<String, Value>) -> Found<Fields> {
    let mut out = Fields::default();
    let mut has_list = false;
    let mut count_gt_one = false;
    for (name, value) in options {
        let name = name.as_str();
        if name == "when" {
            continue;
        }
        if name == "fit" {
            let Some(code) = value.text() else {
                return Err(bad("fit", "an ISO 286 fit class such as k6 or H7"));
            };
            out.fit = Some(code.to_owned());
            continue;
        }
        if name == "travel" {
            match value {
                Value::Number(q) if q.dims == LONG || q.base == 0.0 => {
                    out.travel = Some((Some(0.0), Some(q.base), true));
                }
                Value::List(items) => {
                    let [a, b] = items.as_slice() else {
                        return Err(bad("travel", "a travel range such as 0..150 mm"));
                    };
                    let start = a.number().map(|q| q.base);
                    let end = b.number().map(|q| q.base);
                    out.travel = Some((start, end, true));
                }
                _ => return Err(bad("travel", "a travel range such as 0..150 mm")),
            }
            continue;
        }
        if name == "carries" {
            let text = match value {
                Value::Text(s) => s.clone(),
                other => other.to_string(),
            };
            out.carries = Some(text);
            continue;
        }
        if name == "around"
            && let Value::Number(q) = value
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
                    if index < 2 {
                        has_list = true;
                    }
                    items.as_slice()
                }
                other => std::slice::from_ref(other),
            };
            for item in items {
                let Value::Number(quantity) = item else {
                    return Err(bad(name, "a number or a list of numbers"));
                };
                if quantity.dims != dims && quantity.base.abs() > 0.0 {
                    return Err(bad(name, if index < 3 { "a length" } else { "an angle" }));
                }
                if let Some(list) = out.lists.get_mut(index) {
                    list.push(quantity.clone());
                }
            }
            continue;
        }
        parse_option(scope_path, name, value, &mut out)?;
        if name == "count" && out.count > 1 {
            count_gt_one = true;
        }
    }
    if has_list && count_gt_one {
        return Err(Wrong::new(
            "list in `at`/`across` already copies — remove `count`",
            "remove `count`, or use `pitch` with `count` for even spacing",
        ));
    }
    Ok(out)
}
