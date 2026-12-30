use std::collections::BTreeMap;

use super::helpers::{facing_to_flip, mirror_pose};
use crate::value::{Quantity, Value};
use arc_compiler::check::{JoinWord, no_join_word};
use arc_kernel::solid::Pose;

use super::spot::Spot;
use super::types::{Found, Wrong};

pub(super) const NUMBERS: [&str; 7] = ["at", "across", "lift", "around", "angle", "tilt", "yaw"];
pub(super) const LONG: [i16; 5] = [6, 0, 0, 0, 0];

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
    pub(super) mesh: bool,
    pub(super) gap: Option<f64>,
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
            mesh: false,
            gap: None,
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
            || self.mesh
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

    fn heard(&self, options: &BTreeMap<String, Value>) -> Found<()> {
        const MIDDLE: &str = "`centre = [at, across]` moves the middle of the set";
        let (grid, ring) = (self.grid.is_some(), self.radius.is_some());
        let idle: [(bool, &str, &[&str], &str); 4] = [
            (grid, "beside `grid`", &["r", "count", "around"], "write two joins"),
            (grid, "beside `grid`", &["at", "across"], MIDDLE),
            (ring, "beside `r`", &["at", "across"], MIDDLE),
            (!grid, "without `grid`", &["step"], "write `grid = [3, 2]` with it, or `pitch` with `count` for one row"),
        ];
        for (holds, beside, names, fix) in idle {
            let given = names.iter().find(|name| options.contains_key(**name));
            if let Some(name) = given.filter(|_| holds) {
                return Err(Wrong::new(format!("`{name}` does nothing {beside}"), fix));
            }
        }
        if grid && self.step_xy.is_none() {
            return Err(Wrong::new("`grid` needs `step`, the spacing of its rows and columns", "write step = [30 mm, 20 mm]"));
        }
        Ok(())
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
            out.round = Some(if size.base > 1e-9 { size.base } else { 0.0 });
        }
        ("r", Value::Number(size)) if size.dims == LONG || size.base == 0.0 => {
            if size.base < 0.0 {
                return Err(bad("r", "a non-negative radius"));
            }
            out.radius = Some(size.base);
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
        ("facing", Value::Text(dir)) => {
            let flip = facing_to_flip(dir)
                .map_err(|msg| Wrong::new(msg, "write facing = \"out\" or facing = \"in\""))?;
            out.flip = flip;
        }
        ("mesh", Value::Flag(flag)) => out.mesh = *flag,
        ("round", _) => return Err(bad("round", "a radius, such as 5 mm")),
        ("flip", Value::Flag(flag)) => out.flip = *flag,
        ("overlap", _) => parse_overlap(scope_path, value, out)?,
        ("centre", _) => return Err(bad("centre", "two lengths, [at, across]")),
        ("count", _) => return Err(bad("count", "a whole number")),
        ("flip", _) => return Err(bad("flip", "true or false")),
        _ => {
            return Err(JoinWord::named(name).map_or_else(
                || Wrong::new(no_join_word(name), ""),
                |word| Wrong::new(word.told(), ""),
            ));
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
    out.heard(options)?;
    Ok(out)
}
