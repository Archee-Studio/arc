use arc_design::{Design, Quantity, Value};
use arc_syntax::{Lines as _, unit};

use crate::ask::note::{Note, note};

const SAME: f64 = 0.01;
const FLAT: f64 = 0.999;
const OVER: f64 = 1.001;
const TABLE_OVER: f64 = 1.001;
const STEP_SPEED_RATIO: f64 = 1.01;
const STEP_MAX_EFF: f64 = 0.995;
const FIX: &str = "include stage efficiency between consecutive rotating elements when deriving downstream torque or power";
pub(crate) const TABLE_FIX: &str = "derive downstream power as P_{k+1} = P_k * eta_k (eta_k <= 1), never divide upstream power by efficiency";

#[derive(Clone, Copy, Debug)]
struct Stage {
    speed: f64,
    power: f64,
}

#[derive(Clone, Copy)]
struct UnitDims {
    rpm: Option<[i16; 5]>,
    kw: Option<[i16; 5]>,
    nm: Option<[i16; 5]>,
    kw_factor: Option<f64>,
}

impl UnitDims {
    fn load() -> Self {
        let kw_unit = unit("kW");
        Self {
            rpm: unit("rpm").map(|one| one.dims),
            kw: kw_unit.as_ref().map(|one| one.dims),
            nm: unit("Nm").map(|one| one.dims),
            kw_factor: kw_unit.map(|one| one.factor),
        }
    }

    fn kw(&self, base: f64) -> f64 {
        self.kw_factor.map_or(base, |factor| base / factor)
    }
}

fn quantity(value: Option<&Value>, expected: Option<[i16; 5]>) -> Option<f64> {
    let found = value?.number()?;
    (Some(found.dims) == expected).then_some(found.base)
}

fn stage(row: &Value, units: UnitDims) -> Option<Stage> {
    let speed = quantity(row.field("speed"), units.rpm)?;
    let power = quantity(row.field("power"), units.kw).or_else(|| {
        let torque = quantity(row.field("torque"), units.nm)?;
        Some(speed * torque)
    })?;
    Some(Stage { speed, power })
}

fn declared(design: &Design, units: UnitDims) -> Vec<Option<Stage>> {
    let asked = design.root.hint("cad", "shafts");
    let rows = asked.map(|value| value.field("rows").unwrap_or(value));
    let Some(Value::List(items)) = rows else {
        return Vec::new();
    };
    items.iter().map(|row| stage(row, units)).collect()
}

fn place_with_fix(
    design: &Design,
    cad_place: Option<(&str, usize)>,
    message: String,
    fix: &'static str,
) -> Note {
    if let Some((file, line)) = cad_place {
        return Note {
            file: file.to_owned(),
            line,
            at: format!("{}.cad", design.root.path),
            message,
            fix,
        };
    }
    note(design, &design.root.path, message, fix)
}

fn fill_lower<'a>(raw: &str, buf: &'a mut String) -> &'a str {
    let trimmed = raw.trim();
    buf.clear();
    if trimmed.is_ascii() {
        buf.push_str(trimmed);
        buf.make_ascii_lowercase();
    } else {
        for ch in trimmed.chars() {
            buf.extend(ch.to_lowercase());
        }
    }
    buf.as_str()
}

fn is_power_label(raw: &str, buf: &mut String) -> bool {
    let low = fill_lower(raw, buf);
    if low.contains("power")
        || low.contains("công suất")
        || low.contains("cong suat")
        || low.contains("leistung")
        || low.contains("мощность")
    {
        return true;
    }
    low == "p"
        || low.starts_with("p ")
        || low.starts_with("p(")
        || low.starts_with("p,")
        || low.starts_with("p[")
}

fn is_speed_label(raw: &str, buf: &mut String) -> bool {
    let low = fill_lower(raw, buf);
    if low.contains("speed")
        || low.contains("tốc độ")
        || low.contains("toc do")
        || low.contains("số vòng")
        || low.contains("so vong")
        || low.contains("drehzahl")
        || low.contains("частота")
        || low.contains("rpm")
        || low.contains("vòng/phút")
        || low.contains("vong/phut")
    {
        return true;
    }
    low == "n"
        || low.starts_with("n ")
        || low.starts_with("n(")
        || low.starts_with("n,")
        || low.starts_with("n[")
}

fn parse_locale_number(raw: &str, buf: &mut String) -> Option<f64> {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    let mut has_digit = false;
    let mut last_comma: Option<usize> = None;
    let mut last_dot: Option<usize> = None;
    let mut needs_clean = false;
    for (i, &byte) in bytes.iter().enumerate() {
        if byte.is_ascii_digit() {
            has_digit = true;
        } else if byte == b',' {
            last_comma = Some(i);
            needs_clean = true;
        } else if byte == b'.' {
            last_dot = Some(i);
        } else if byte != b'-' && byte != b'+' {
            needs_clean = true;
        }
    }
    if !has_digit {
        return None;
    }
    if !needs_clean {
        return trimmed.parse::<f64>().ok().filter(|v| v.is_finite());
    }
    let mode = match (last_comma, last_dot) {
        (Some(c), Some(d)) if c > d => 1u8,
        (Some(_), Some(_)) => 2u8,
        (Some(_), None) => 3u8,
        _ => 0u8,
    };
    buf.clear();
    for &byte in bytes {
        if byte.is_ascii_digit() || byte == b'-' || byte == b'+' {
            buf.push(char::from(byte));
        } else if byte == b'.' {
            if mode != 1 {
                buf.push('.');
            }
        } else if byte == b',' && (mode == 1 || mode == 3) {
            buf.push('.');
        }
    }
    buf.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn unit_scale_slow(trimmed: &str) -> f64 {
    let low = trimmed.to_lowercase();
    if low.ends_with("mw") {
        1e6
    } else if low.ends_with("kw") {
        1e3
    } else if low.ends_with("hp") || low.ends_with("cv") {
        745.7
    } else {
        1.0
    }
}

fn unit_scale(raw: &str) -> f64 {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    let Some(start) = bytes.len().checked_sub(2) else {
        return 1.0;
    };
    let Some(tail) = bytes.get(start..) else {
        return 1.0;
    };
    if !tail.is_ascii() {
        return unit_scale_slow(trimmed);
    }
    let first = tail.first().map(u8::to_ascii_lowercase);
    let second = tail.get(1).map(u8::to_ascii_lowercase);
    match (first, second) {
        (Some(b'm'), Some(b'w')) => 1e6,
        (Some(b'k'), Some(b'w')) => 1e3,
        (Some(b'h'), Some(b'p')) | (Some(b'c'), Some(b'v')) => 745.7,
        _ => 1.0,
    }
}

fn cell_power(cell: &Value, buf: &mut String) -> Option<f64> {
    match cell {
        Value::Number(qty) => Some(qty.base),
        Value::Text(text) => parse_locale_number(text, buf).map(|val| val * unit_scale(text)),
        _ => None,
    }
}

fn col_label(headers: &[&str], col: usize) -> String {
    headers
        .get(col)
        .copied()
        .filter(|s| !s.is_empty())
        .map_or_else(|| format!("col {col}"), str::to_owned)
}

fn fill_table_speeds(
    rows: &[Value],
    speeds: &mut Vec<Option<f64>>,
    num_buf: &mut String,
    low_buf: &mut String,
) {
    speeds.clear();
    let Some(cells) = rows.iter().find_map(|row| {
        let Value::List(cells) = row else {
            return None;
        };
        let label = cells.first().and_then(Value::text)?;
        is_speed_label(label, low_buf).then_some(cells)
    }) else {
        return;
    };
    speeds.resize(cells.len(), None);
    for (col, cell) in cells.iter().enumerate().skip(1) {
        if let Some(val) = cell_power(cell, num_buf)
            && val > 0.0
            && let Some(slot) = speeds.get_mut(col)
        {
            *slot = Some(val);
        }
    }
}

fn check_table_row(
    design: &Design,
    cad_place: Option<(&str, usize)>,
    headers: &[&str],
    speeds: &[Option<f64>],
    cells: &[Value],
    num_buf: &mut String,
    out: &mut Vec<Note>,
) {
    let mut prev: Option<(usize, f64)> = None;
    for (col, cell) in cells.iter().enumerate().skip(1) {
        let Some(val) = cell_power(cell, num_buf) else {
            continue;
        };
        if val <= 0.0 {
            continue;
        }
        if let Some((col_a, a)) = prev {
            let sa = speeds.get(col_a).copied().flatten();
            let sb = speeds.get(col).copied().flatten();
            let ratio = match (sa, sb) {
                (Some(x), Some(y)) if x > 0.0 && y > 0.0 => Some(x / y),
                _ => None,
            };
            let limit = if ratio.is_some_and(|r| r > STEP_SPEED_RATIO) {
                a * STEP_MAX_EFF
            } else {
                a * TABLE_OVER
            };
            if val > limit {
                let name_a = col_label(headers, col_a);
                let name_b = col_label(headers, col);
                let message = match ratio.filter(|r| *r > STEP_SPEED_RATIO) {
                    Some(r) if val <= a * TABLE_OVER => format!(
                        "power table exceeds 99.5% stage efficiency along reduction ({name_a} -> {name_b}, ratio {r:.2}): {a:.3} -> {val:.3}"
                    ),
                    _ => format!(
                        "power table increases along passive stage ({name_a} -> {name_b}): {a:.3} -> {val:.3}"
                    ),
                };
                out.push(place_with_fix(design, cad_place, message, TABLE_FIX));
            }
        }
        prev = Some((col, val));
    }
}

fn check_tables(design: &Design, cad_place: Option<(&str, usize)>, out: &mut Vec<Note>) {
    let tables = match design.root.hint("cad", "tables") {
        Some(Value::List(items)) => items.as_slice(),
        Some(one) => std::slice::from_ref(one),
        None => return,
    };
    let mut headers: Vec<&str> = Vec::new();
    let mut speeds: Vec<Option<f64>> = Vec::new();
    let mut num_buf = String::with_capacity(32);
    let mut low_buf = String::with_capacity(32);
    for table in tables {
        let Some(Value::List(rows)) = table.field("rows") else {
            continue;
        };
        headers.clear();
        if let Some(Value::List(cells)) = rows.first() {
            headers.extend(cells.iter().map(|cell| cell.text().unwrap_or("")));
        }
        fill_table_speeds(rows, &mut speeds, &mut num_buf, &mut low_buf);
        for row in rows {
            let Value::List(cells) = row else {
                continue;
            };
            let Some(label) = cells.first().and_then(Value::text) else {
                continue;
            };
            if is_power_label(label, &mut low_buf) {
                check_table_row(
                    design,
                    cad_place,
                    &headers,
                    &speeds,
                    cells,
                    &mut num_buf,
                    out,
                );
            }
        }
    }
}

fn check_stages(
    design: &Design,
    cad_place: Option<(&str, usize)>,
    units: UnitDims,
    stages: &[Option<Stage>],
    out: &mut Vec<Note>,
) {
    for (index, pair) in stages.windows(2).enumerate() {
        let [Some(a), Some(b)] = pair else {
            continue;
        };
        if a.speed <= 0.0 || b.speed <= 0.0 || a.power <= 0.0 || b.power <= 0.0 {
            continue;
        }
        let ratio = a.speed / b.speed;
        if (ratio - 1.0).abs() <= SAME {
            continue;
        }
        let max_eff = if ratio > STEP_SPEED_RATIO {
            STEP_MAX_EFF
        } else {
            FLAT
        };
        if b.power <= a.power * max_eff {
            continue;
        }
        let reason = if b.power > a.power * OVER {
            "exceeds input power"
        } else if b.power >= a.power * FLAT {
            "shows no power loss"
        } else {
            "exceeds 99.5% stage efficiency"
        };
        let message = format!(
            "stage {} to stage {} (ratio {ratio:.3}) {reason}: {:.3} kW -> {:.3} kW",
            index + 1,
            index + 2,
            units.kw(a.power),
            units.kw(b.power),
        );
        out.push(place_with_fix(design, cad_place, message, FIX));
    }
}

pub(crate) fn check(design: &Design) -> Vec<Note> {
    let units = UnitDims::load();
    let cad_place = design
        .root
        .facts
        .iter()
        .find(|fact| fact.name == "cad")
        .map(|fact| (fact.file.as_str(), fact.line));
    let stages = declared(design, units);
    let mut out = Vec::new();
    if !stages.is_empty() {
        check_stages(design, cad_place, units, &stages, &mut out);
    } else if !matches!(design.root.hint("cad", "shafts"), Some(Value::Flag(false))) {
        let auto: Vec<Option<Stage>> = arc_cad::shafts(&design.root)
            .into_iter()
            .map(|spin| {
                Some(Stage {
                    speed: spin.speed,
                    power: spin.power(),
                })
            })
            .collect();
        check_stages(design, cad_place, units, &auto, &mut out);
    }
    check_tables(design, cad_place, &mut out);
    out
}

pub(crate) fn quote(design: &Design, out: &mut String) {
    let asked = design.root.hint("cad", "shafts");
    let columns = arc_design::columns(&design.root, asked);
    if columns.len() < 2 || asked.and_then(Value::flag) == Some(false) {
        return;
    }
    let told = |base: f64, name: &str| {
        let factor = unit(name).map_or(1.0, |one| one.factor);
        format!("{} {name}", Quantity::plain(neat(base / factor)))
    };
    let shafts = columns.iter().map(|(label, spin)| {
        let (power, torque) = (told(spin.power(), "kW"), told(spin.torque, "Nm"));
        format!("{label} {power}, {}, {torque}", told(spin.speed, "rpm"))
    });
    let load = if arc_design::at_peak(&design.root) {
        " at the highest load"
    } else {
        ""
    };
    out.line(format_args!(
        "shafts{load}, as the sheet and the report print them, so quote these: {}",
        shafts.collect::<Vec<_>>().join("; ")
    ));
}

fn neat(value: f64) -> f64 {
    let whole = value.abs().max(1e-6).log10().floor();
    let step = 10_f64.powf((3.0 - whole).max(0.0));
    (value * step).round() / step
}

#[cfg(test)]
#[path = "train.test.rs"]
mod tests;
