use std::f64::consts::TAU;

use arc_syntax::unit;
use serde::{Deserialize, Serialize};

use super::{ContractFinding, ContractKind, ContractSeverity, terms};
use crate::model::{Design, Node};
use crate::value::Value;

const POWER_OVER_FLAT: f64 = 1.001;
const REDUCTION_RATIO_MIN: f64 = 1.01;
const REDUCTION_MAX_EFF: f64 = 0.995;
const SPEED_RATIO_TOL: f64 = 0.03;
const TORQUE_POWER_TOL: f64 = 0.05;

const POWER_FIX: &str = "derive downstream power as P_{i+1} = P_i * eta_i (eta_i <= 1)";
const SPEED_FIX: &str = "align output speed with n_out = n_in / u for the declared ratio";
const TORQUE_FIX: &str = "derive torque as T = P / omega (P in W, omega in rad/s, T in Nm)";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationReport {
    pub stages_checked: usize,
    pub tables_checked: usize,
    pub findings: Vec<ContractFinding>,
}

impl ConservationReport {
    #[must_use]
    pub fn passed(&self) -> bool {
        self.findings.iter().all(|f| !f.is_error())
    }
}

#[derive(Clone, Debug)]
struct StagePoint {
    label: String,
    power_w: Option<f64>,
    speed_rads: Option<f64>,
    torque_nm: Option<f64>,
    ratio: Option<f64>,
}

fn dims_of(name: &str) -> Option<[i16; 5]> {
    unit(name).map(|found| found.dims)
}

fn parse_locale_number(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    let mut buf = [0u8; 64];
    let mut len = 0usize;
    let mut has_digit = false;
    let mut last_comma = None;
    let mut last_dot = None;
    for (idx, b) in trimmed.bytes().enumerate() {
        let keep = b.is_ascii_digit()
            || matches!(b, b'.' | b',')
            || (idx == 0 && matches!(b, b'-' | b'+'));
        if keep {
            has_digit |= b.is_ascii_digit();
            if b == b',' {
                last_comma = Some(len);
            } else if b == b'.' {
                last_dot = Some(len);
            }
            let Some(slot) = buf.get_mut(len) else {
                return parse_locale_number_heap(trimmed);
            };
            *slot = b;
            len += 1;
        } else if len > 0 {
            break;
        }
    }
    if len == 0 || !has_digit {
        return None;
    }
    let slice = buf.get(..len)?;
    let (drop_byte, swap_comma) = match (last_comma, last_dot) {
        (Some(c), Some(d)) if c > d => (b'.', true),
        (Some(_), Some(_)) => (b',', false),
        (Some(_), None) => (0, true),
        _ => {
            return std::str::from_utf8(slice)
                .ok()?
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite());
        }
    };
    let mut out = [0u8; 64];
    let mut olen = 0usize;
    for &b in slice {
        if b == drop_byte {
            continue;
        }
        if let Some(slot) = out.get_mut(olen) {
            *slot = if swap_comma && b == b',' { b'.' } else { b };
        }
        olen += 1;
    }
    std::str::from_utf8(out.get(..olen)?)
        .ok()?
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn parse_locale_number_heap(trimmed: &str) -> Option<f64> {
    let mut cleaned = String::new();
    for (idx, ch) in trimmed.char_indices() {
        if ch.is_ascii_digit() || matches!(ch, '.' | ',') || (idx == 0 && matches!(ch, '-' | '+')) {
            cleaned.push(ch);
        } else if !cleaned.is_empty() {
            break;
        }
    }
    if cleaned.is_empty() || !cleaned.chars().any(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let norm = match (cleaned.rfind(','), cleaned.rfind('.')) {
        (Some(c), Some(d)) if c > d => cleaned.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => cleaned.replace(',', ""),
        (Some(_), None) => cleaned.replace(',', "."),
        _ => cleaned,
    };
    norm.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn power_scale(raw: &str) -> f64 {
    let trimmed = raw.trim();
    if trimmed.ends_with("mW") {
        return 1e-3;
    }
    if trimmed.ends_with("MW") {
        return 1e6;
    }
    let s = trimmed.to_ascii_lowercase();
    if s.ends_with("_mw") {
        1e-3
    } else if s.ends_with("_kw") || s.contains("kw") || s == "p" {
        1e3
    } else if s.ends_with("_w") || s.contains("watt") {
        1.0
    } else if s.ends_with("hp") || s.ends_with("cv") {
        745.7
    } else if s.contains("power") {
        1e3
    } else {
        1.0
    }
}

fn compact_lower_eq(raw: &str, needle: &[u8]) -> bool {
    let mut buf = [0u8; 64];
    let mut len = 0usize;
    let fallback = |s: &str| {
        let compact: String = s
            .to_ascii_lowercase()
            .chars()
            .filter(|c| !matches!(c, '·' | '-' | '_' | ' ' | '.'))
            .collect();
        std::str::from_utf8(needle).is_ok_and(|n| compact.contains(n))
    };
    for ch in raw.chars() {
        if matches!(ch, '·' | '-' | '_' | ' ' | '.') {
            continue;
        }
        if !ch.is_ascii() {
            return fallback(raw);
        }
        let (Ok(byte), Some(slot)) = (u8::try_from(ch.to_ascii_lowercase()), buf.get_mut(len))
        else {
            return fallback(raw);
        };
        *slot = byte;
        len += 1;
    }
    buf.get(..len)
        .is_some_and(|s| s.windows(needle.len()).any(|w| w == needle))
}

fn compact_lower_ends_with(raw: &str, suffix: &[u8]) -> bool {
    let mut matched = 0usize;
    let mut it = raw
        .chars()
        .rev()
        .filter(|ch| !matches!(ch, '·' | '-' | '_' | ' ' | '.'));
    for &expected in suffix.iter().rev() {
        let Some(ch) = it.next() else {
            return false;
        };
        if !ch.is_ascii() || u8::try_from(ch.to_ascii_lowercase()).ok() != Some(expected) {
            return false;
        }
        matched += 1;
    }
    matched == suffix.len()
}

fn torque_scale(s: &str) -> f64 {
    if compact_lower_eq(s, b"knm") {
        1e3
    } else if compact_lower_eq(s, b"nmm") {
        1e-3
    } else {
        1.0
    }
}

pub(super) fn parse_power_w(value: &Value, hint: &str) -> Option<f64> {
    match value {
        Value::Number(q) if Some(q.dims) == dims_of("kW") => Some(q.base / 1e6),
        Value::Number(q) if q.dims == [0; 5] => Some(q.base * power_scale(hint)),
        Value::Text(t) => {
            let trimmed = t.trim();
            let low = trimmed.to_ascii_lowercase();
            let scale = if low.ends_with("mw")
                || low.ends_with("kw")
                || low.ends_with("hp")
                || low.ends_with("cv")
                || low.ends_with('w')
            {
                power_scale(trimmed)
            } else {
                power_scale(hint)
            };
            parse_locale_number(t).map(|v| v * scale)
        }
        _ => None,
    }
}

fn parse_speed_rads(value: &Value, hint: &str) -> Option<f64> {
    match value {
        Value::Number(q) if Some(q.dims) == dims_of("rpm") => Some(q.base),
        Value::Number(q) if q.dims == [0; 5] => {
            Some(if hint.to_ascii_lowercase().contains("rad") {
                q.base
            } else {
                q.base * TAU / 60.0
            })
        }
        Value::Text(t) => {
            let v = parse_locale_number(t)?;
            Some(if t.to_ascii_lowercase().contains("rad") {
                v
            } else {
                v * TAU / 60.0
            })
        }
        _ => None,
    }
}

pub(super) fn parse_torque_nm(value: &Value, hint: &str) -> Option<f64> {
    match value {
        Value::Number(q) if Some(q.dims) == dims_of("Nm") => Some(q.base / 1e6),
        Value::Number(q) if q.dims == [0; 5] => {
            Some(q.base * torque_scale(&hint.to_ascii_lowercase()))
        }
        Value::Text(t) => {
            let scale = if compact_lower_ends_with(t, b"knm") {
                1e3
            } else if compact_lower_ends_with(t, b"nmm") {
                1e-3
            } else {
                torque_scale(hint)
            };
            parse_locale_number(t).map(|v| v * scale)
        }
        _ => None,
    }
}

fn parse_ratio(value: &Value) -> Option<f64> {
    match value {
        Value::Number(q) if q.dims == [0; 5] && q.base.is_finite() && q.base > 0.0 => Some(q.base),
        Value::Text(t) => parse_locale_number(t).filter(|v| *v > 0.0),
        _ => None,
    }
}

fn label_matches(raw: &str, words: &[&str], short: &[&str]) -> bool {
    let trimmed = raw.trim();
    let low = trimmed.to_ascii_lowercase();
    words.iter().any(|w| low.contains(w))
        || short.iter().any(|s| {
            low.strip_prefix(s).is_some_and(|rest| {
                rest.is_empty() || matches!(rest.as_bytes().first(), Some(b' ' | b'(' | b'['))
            })
        })
}

fn find_first<'a, S: AsRef<str>>(node: &'a Node, names: &'a [S]) -> Option<(&'a str, &'a Value)> {
    names
        .iter()
        .find_map(|n| node.fact(n.as_ref()).map(|v| (n.as_ref(), v)))
}

fn check_point_torque(part: &str, s: &StagePoint, out: &mut Vec<ContractFinding>) {
    let (Some(p), Some(w), Some(t)) = (s.power_w, s.speed_rads, s.torque_nm) else {
        return;
    };
    if p <= 0.0 || w <= 0.0 || t <= 0.0 {
        return;
    }
    let expected = p / w;
    let rel_err = (t - expected).abs() / expected;
    if rel_err > TORQUE_POWER_TOL {
        out.push(ContractFinding {
            kind: ContractKind::Conservation,
            severity: ContractSeverity::Error,
            part: part.to_owned(),
            message: format!(
                "stage `{}` violates T = P / omega: T={t:.3} Nm vs {expected:.3} Nm ({:.1}% off)",
                s.label,
                rel_err * 100.0
            ),
            fix: TORQUE_FIX.to_owned(),
            machine_fix: None,
        });
    }
}

fn check_pair(part: &str, a: &StagePoint, b: &StagePoint, out: &mut Vec<ContractFinding>) {
    if let (Some(pa), Some(pb)) = (a.power_w, b.power_w)
        && pa > 0.0
        && pb > 0.0
    {
        let ratio = match (a.speed_rads, b.speed_rads) {
            (Some(sa), Some(sb)) if sa > 0.0 && sb > 0.0 => Some(sa / sb),
            _ => None,
        };
        let limit = if ratio.is_some_and(|r| r > REDUCTION_RATIO_MIN) {
            pa * REDUCTION_MAX_EFF
        } else {
            pa * POWER_OVER_FLAT
        };
        if pb > limit {
            let reason = if pb > pa * POWER_OVER_FLAT {
                "power increases downstream"
            } else {
                "power exceeds 99.5% efficiency along reduction"
            };
            out.push(ContractFinding {
                kind: ContractKind::Conservation,
                severity: ContractSeverity::Error,
                part: part.to_owned(),
                message: format!(
                    "{reason} (`{}` -> `{}`): {:.3} kW -> {:.3} kW",
                    a.label,
                    b.label,
                    pa / 1e3,
                    pb / 1e3
                ),
                fix: POWER_FIX.to_owned(),
                machine_fix: None,
            });
        }
    }
    if let (Some(sa), Some(sb), Some(u)) = (a.speed_rads, b.speed_rads, b.ratio.or(a.ratio))
        && sa > 0.0
        && sb > 0.0
        && u > 0.0
    {
        let expected = sa / u;
        if (sb - expected).abs() / expected > SPEED_RATIO_TOL {
            out.push(ContractFinding {
                kind: ContractKind::Conservation,
                severity: ContractSeverity::Error,
                part: part.to_owned(),
                message: format!(
                    "speed-ratio mismatch (`{}` -> `{}`, u={u:.3}): {:.1} -> {:.1} rpm vs {:.1} rpm",
                    a.label,
                    b.label,
                    sa * 60.0 / TAU,
                    sb * 60.0 / TAU,
                    expected * 60.0 / TAU
                ),
                fix: SPEED_FIX.to_owned(),
                machine_fix: None,
            });
        }
    }
}

fn eval_sequence(part: &str, stages: &[StagePoint], report: &mut ConservationReport) {
    report.stages_checked += stages.len();
    for stage in stages {
        check_point_torque(part, stage, &mut report.findings);
    }
    for pair in stages.windows(2) {
        if let [a, b] = pair {
            check_pair(part, a, b, &mut report.findings);
        }
    }
}

fn check_stage_hints(design: &Design, report: &mut ConservationReport) {
    let Some(asked) = design.root.hint("cad", "shafts") else {
        return;
    };
    let Value::List(items) = asked.field("rows").unwrap_or(asked) else {
        return;
    };
    let stages: Vec<StagePoint> = items
        .iter()
        .enumerate()
        .map(|(idx, row)| StagePoint {
            label: row
                .field("name")
                .or_else(|| row.field("label"))
                .and_then(Value::text)
                .map_or_else(|| format!("stage {}", idx + 1), str::to_owned),
            power_w: row
                .field("power")
                .and_then(|v| parse_power_w(v, "power_kw")),
            speed_rads: row.field("speed").and_then(|v| parse_speed_rads(v, "rpm")),
            torque_nm: row.field("torque").and_then(|v| parse_torque_nm(v, "nm")),
            ratio: row
                .field("ratio")
                .or_else(|| row.field("u"))
                .and_then(parse_ratio),
        })
        .collect();
    eval_sequence(&design.root.path, &stages, report);
}

fn row_cells(row: &Value) -> Option<&[Value]> {
    match row {
        Value::List(cells) => Some(cells.as_slice()),
        _ => None,
    }
}

fn extract_table_stages(rows: &[Value]) -> Vec<StagePoint> {
    let headers: Vec<String> = rows
        .first()
        .and_then(row_cells)
        .map(|cells| {
            cells
                .iter()
                .map(|c| c.text().unwrap_or("").to_owned())
                .collect()
        })
        .unwrap_or_default();
    let (mut p_row, mut n_row, mut t_row, mut u_row) = (None, None, None, None);
    for row in rows {
        let Some(cells) = row_cells(row) else {
            continue;
        };
        let Some(lbl) = cells.first().and_then(Value::text) else {
            continue;
        };
        if p_row.is_none()
            && label_matches(
                lbl,
                &["power", "công suất", "cong suat", "leistung", "мощность"],
                &["p"],
            )
        {
            p_row = Some((lbl, cells));
        } else if n_row.is_none()
            && label_matches(
                lbl,
                &[
                    "speed",
                    "rpm",
                    "tốc độ",
                    "toc do",
                    "số vòng",
                    "drehzahl",
                    "частота",
                ],
                &["n"],
            )
        {
            n_row = Some((lbl, cells));
        } else if t_row.is_none()
            && label_matches(
                lbl,
                &[
                    "torque",
                    "moment",
                    "mô-men",
                    "mo-men",
                    "drehmoment",
                    "момент",
                ],
                &["t"],
            )
        {
            t_row = Some((lbl, cells));
        } else if u_row.is_none() && label_matches(lbl, &["ratio", "tỷ số", "ty so"], &["u", "i"])
        {
            u_row = Some((lbl, cells));
        }
    }
    let cols = [p_row, n_row, t_row, u_row]
        .into_iter()
        .flatten()
        .map(|(_, c)| c.len())
        .max()
        .unwrap_or(0);
    let mut out = Vec::new();
    for col in 1..cols {
        let power_w = p_row.and_then(|(l, c)| c.get(col).and_then(|v| parse_power_w(v, l)));
        let speed_rads = n_row.and_then(|(l, c)| c.get(col).and_then(|v| parse_speed_rads(v, l)));
        let torque_nm = t_row.and_then(|(l, c)| c.get(col).and_then(|v| parse_torque_nm(v, l)));
        let ratio = u_row.and_then(|(_, c)| c.get(col).and_then(parse_ratio));
        if power_w.is_some() || speed_rads.is_some() || torque_nm.is_some() {
            let label = headers
                .get(col)
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(|| format!("col {col}"));
            out.push(StagePoint {
                label,
                power_w,
                speed_rads,
                torque_nm,
                ratio,
            });
        }
    }
    out
}

fn check_tables(design: &Design, report: &mut ConservationReport) {
    let tables = match design.root.hint("cad", "tables") {
        Some(Value::List(items)) => items.as_slice(),
        Some(one) => std::slice::from_ref(one),
        None => return,
    };
    for table in tables {
        if let Some(Value::List(rows)) = table.field("rows") {
            report.tables_checked += 1;
            let stages = extract_table_stages(rows);
            eval_sequence(&design.root.path, &stages, report);
        }
    }
}

fn stage_order_key(name: &str) -> Option<(u8, usize)> {
    let low = name.to_ascii_lowercase();
    if matches!(low.as_str(), "in" | "input" | "motor" | "drive_in") {
        return Some((0, 0));
    }
    if matches!(low.as_str(), "out" | "output" | "load" | "drive_out") {
        return Some((2, usize::MAX));
    }
    let digits: String = low
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if digits.is_empty() {
        return None;
    }
    let prefix = low.strip_suffix(&digits)?;
    if terms()
        .stage_prefixes
        .iter()
        .any(|w| prefix.contains(w.as_str()))
        || prefix.ends_with('_')
    {
        digits.parse::<usize>().ok().map(|i| (1, i))
    } else {
        None
    }
}

fn check_node_stages(design: &Design, report: &mut ConservationReport) {
    let mut staged = Vec::new();
    for child in &design.root.nodes {
        let Some(order) = stage_order_key(&child.name) else {
            continue;
        };
        let power_w = find_first(child, &["power", "power_kw", "p_kw", "p"])
            .and_then(|(k, v)| parse_power_w(v, k));
        let speed_rads = find_first(child, &["speed", "speed_rpm", "rpm", "n_rpm", "n"])
            .and_then(|(k, v)| parse_speed_rads(v, k));
        let torque_nm = find_first(child, &["torque", "torque_nm", "t_nm", "t"])
            .and_then(|(k, v)| parse_torque_nm(v, k));
        let ratio = find_first(child, &["ratio", "u"]).and_then(|(_, v)| parse_ratio(v));
        if power_w.is_some() || speed_rads.is_some() || torque_nm.is_some() {
            staged.push((
                order,
                StagePoint {
                    label: child.path.clone(),
                    power_w,
                    speed_rads,
                    torque_nm,
                    ratio,
                },
            ));
        }
    }
    if !staged.is_empty() {
        staged.sort_by_key(|(o, _)| *o);
        let stages: Vec<StagePoint> = staged.into_iter().map(|(_, p)| p).collect();
        eval_sequence(&design.root.path, &stages, report);
    }
}

fn check_root_triplets(design: &Design, report: &mut ConservationReport) {
    for node in design.root.walk() {
        let power_w =
            find_first(node, &["power", "power_kw", "p_kw"]).and_then(|(k, v)| parse_power_w(v, k));
        let speed_rads = find_first(node, &["speed", "speed_rpm", "rpm", "n_rpm"])
            .and_then(|(k, v)| parse_speed_rads(v, k));
        let torque_nm = find_first(node, &["torque", "torque_nm", "t_nm"])
            .and_then(|(k, v)| parse_torque_nm(v, k));
        if power_w.is_some() && speed_rads.is_some() && torque_nm.is_some() {
            report.stages_checked += 1;
            check_point_torque(
                &node.path,
                &StagePoint {
                    label: node.path.clone(),
                    power_w,
                    speed_rads,
                    torque_nm,
                    ratio: None,
                },
                &mut report.findings,
            );
        }
        let p_in = find_first(node, &["p_in", "power_in", "input_power", "p_in_kw"])
            .and_then(|(k, v)| parse_power_w(v, k));
        let p_out = find_first(node, &["p_out", "power_out", "output_power", "p_out_kw"])
            .and_then(|(k, v)| parse_power_w(v, k));
        let n_in = find_first(node, &["n_in", "speed_in", "input_speed", "n_in_rpm"])
            .and_then(|(k, v)| parse_speed_rads(v, k));
        let n_out = find_first(node, &["n_out", "speed_out", "output_speed", "n_out_rpm"])
            .and_then(|(k, v)| parse_speed_rads(v, k));
        let ratio = find_first(node, &terms().ratio_keys).and_then(|(_, v)| parse_ratio(v));
        if (p_in.is_some() && p_out.is_some())
            || (n_in.is_some() && n_out.is_some() && ratio.is_some())
        {
            let pair = [
                StagePoint {
                    label: format!("{}.in", node.path),
                    power_w: p_in,
                    speed_rads: n_in,
                    torque_nm: None,
                    ratio,
                },
                StagePoint {
                    label: format!("{}.out", node.path),
                    power_w: p_out,
                    speed_rads: n_out,
                    torque_nm: None,
                    ratio,
                },
            ];
            eval_sequence(&node.path, &pair, report);
        }
    }
}

#[must_use]
pub fn check_conservation(design: &Design) -> ConservationReport {
    let mut report = ConservationReport::default();
    check_stage_hints(design, &mut report);
    check_tables(design, &mut report);
    check_node_stages(design, &mut report);
    check_root_triplets(design, &mut report);
    report
}
