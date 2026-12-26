use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::check::crossing;
use crate::flat::{Ink, P2, Path2};
use crate::paper::{Item, Sheet, TABLE};
use crate::standard::Projection;

const PART: &str = "ARC_PART";
const BOM_HEADS: [&str; 9] = ["NO", "NO.", "POS", "POS.", "ITEM", "STT", "TT", "№", "序号"];
const LEADER_MIN_DEG: f64 = 15.0;
const LEADER_MAX_DEG: f64 = 75.0;
const ANGLE_EPS_DEG: f64 = 1e-6;
const HATCH_PARALLEL_TOL_DEG: f64 = 3.0;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BomAudit {
    pub bom_items: Vec<usize>,
    pub balloon_items: Vec<usize>,
    pub uncalled_bom: Vec<usize>,
    pub orphan_balloons: Vec<usize>,
}

impl BomAudit {
    #[must_use]
    pub fn is_bijection(&self) -> bool {
        self.uncalled_bom.is_empty() && self.orphan_balloons.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaderIssueKind {
    ParallelToHatch,
    ShallowOrSteep,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeaderIssue {
    pub kind: LeaderIssueKind,
    pub angle_deg: f64,
    pub from: P2,
    pub to: P2,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetAudit {
    pub bom: BomAudit,
    pub projection_symbol: Option<Projection>,
    pub projection_mismatch: Option<(Projection, Projection)>,
    pub leader_issues: Vec<LeaderIssue>,
}

fn is_bom_head(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let upper = trimmed.to_ascii_uppercase();
    BOM_HEADS
        .iter()
        .any(|head| upper == *head || trimmed == *head)
}

fn parse_item_no(text: &str) -> Option<usize> {
    let number = text.trim().parse::<usize>().ok()?;
    (number > 0).then_some(number)
}

fn collect_balloon_numbers(items: &[Item]) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    for item in items {
        if let Item::Sign(sign) = item
            && sign.name == PART
        {
            for tag in &sign.tags {
                if let Some(number) = parse_item_no(&tag.words.text) {
                    out.insert(number);
                }
            }
        }
    }
    out
}

fn collect_bom_numbers(frame: &[Item]) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    for item in frame {
        let Item::Sign(sign) = item else {
            continue;
        };
        if sign.name != TABLE {
            continue;
        }
        let Some(grid) = &sign.grid else {
            continue;
        };
        let max_row = grid.rows.len().saturating_sub(1);
        let head = grid
            .slots
            .iter()
            .filter(|slot| is_bom_head(&slot.text) && (slot.row == max_row || slot.row == 0))
            .max_by_key(|slot| slot.row);
        let Some(head) = head else {
            continue;
        };
        let mut column_numbers = Vec::new();
        let mut valid_column = true;
        for slot in &grid.slots {
            if slot.column != head.column || slot.row == head.row {
                continue;
            }
            let trimmed = slot.text.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(number) = parse_item_no(trimmed) {
                column_numbers.push(number);
            } else {
                valid_column = false;
                break;
            }
        }
        if valid_column && !column_numbers.is_empty() {
            out.extend(column_numbers);
        }
    }
    out
}

#[must_use]
pub fn bom_audit(sheet: &Sheet) -> BomAudit {
    let bom_set = collect_bom_numbers(&sheet.frame);
    let balloon_set = collect_balloon_numbers(&sheet.items);
    let uncalled_bom = bom_set.difference(&balloon_set).copied().collect();
    let orphan_balloons = balloon_set.difference(&bom_set).copied().collect();
    BomAudit {
        bom_items: bom_set.into_iter().collect(),
        balloon_items: balloon_set.into_iter().collect(),
        uncalled_bom,
        orphan_balloons,
    }
}

fn endpoints_match(a: P2, b: P2, tol: f64) -> bool {
    a.to(b) <= tol
}

fn has_edge(lines: &[(P2, P2)], p: P2, q: P2, tol: f64) -> bool {
    lines.iter().any(|&(a, b)| {
        (endpoints_match(a, p, tol) && endpoints_match(b, q, tol))
            || (endpoints_match(a, q, tol) && endpoints_match(b, p, tol))
    })
}

fn vertical_bounds(seg: (P2, P2)) -> (f64, P2, P2) {
    let (a, b) = seg;
    let mid_x = f64::midpoint(a.x, b.x);
    if a.y <= b.y {
        (mid_x, a, b)
    } else {
        (mid_x, b, a)
    }
}

#[must_use]
pub fn projection_symbol(sheet: &Sheet) -> Option<Projection> {
    let mut circles: Vec<(P2, f64)> = Vec::new();
    let mut lines: Vec<(P2, P2)> = Vec::new();
    for item in &sheet.frame {
        let items = match item {
            Item::Sign(sign) => sign.placed(),
            other => vec![other.clone()],
        };
        for flat in items {
            let Item::Stroke(stroke) = flat else {
                continue;
            };
            if stroke.ink != Ink::Outline {
                continue;
            }
            match stroke.path {
                Path2::Arc {
                    center,
                    radius,
                    sweep,
                    ..
                } if radius > 0.2 && (sweep.abs() - TAU).abs() < 1e-3 => {
                    circles.push((center, radius));
                }
                Path2::Line(a, b) if a.to(b) > 0.2 => {
                    lines.push((a, b));
                }
                _ => {}
            }
        }
    }
    for (i, &(c1, r1)) in circles.iter().enumerate() {
        for &(c2, r2) in circles.iter().skip(i + 1) {
            if c1.to(c2) > 0.2 {
                continue;
            }
            let (r_small, r_big) = if r1 <= r2 { (r1, r2) } else { (r2, r1) };
            if r_big < r_small * 1.4 || r_big > r_small * 2.6 {
                continue;
            }
            let center = c1.mix(c2, 0.5);
            let tol = 0.35 * r_big;
            let verticals: Vec<(f64, P2, P2, f64)> = lines
                .iter()
                .filter(|&&(a, b)| (a.x - b.x).abs() <= 0.1 * r_big)
                .map(|&seg| {
                    let (mid_x, lo, hi) = vertical_bounds(seg);
                    (mid_x, lo, hi, (hi.y - lo.y).abs())
                })
                .filter(|&(mid_x, lo, hi, _)| {
                    (f64::midpoint(lo.y, hi.y) - center.y).abs() <= tol
                        && (mid_x - center.x).abs() <= 8.0 * r_big
                })
                .collect();
            for &(n_x, n_lo, n_hi, n_len) in &verticals {
                if (n_len - 2.0 * r_small).abs() > 0.3 * r_big {
                    continue;
                }
                for &(w_x, w_lo, w_hi, w_len) in &verticals {
                    if (w_len - 2.0 * r_big).abs() > 0.3 * r_big {
                        continue;
                    }
                    if (w_x - n_x).abs() <= 0.5 * r_big {
                        continue;
                    }
                    if has_edge(&lines, n_lo, w_lo, tol) && has_edge(&lines, n_hi, w_hi, tol) {
                        let cone_mid = f64::midpoint(n_x, w_x);
                        let cone_dir = w_x - n_x;
                        let circle_side = center.x - cone_mid;
                        return Some(if circle_side * cone_dir > 0.0 {
                            Projection::First
                        } else {
                            Projection::Third
                        });
                    }
                }
            }
        }
    }
    None
}

struct HatchRegion {
    loops: Vec<Vec<P2>>,
    angles: Vec<f64>,
}

fn point_in_hatch(point: P2, loops: &[Vec<P2>]) -> bool {
    let mut inside = false;
    for ring in loops {
        let len = ring.len();
        if len < 3 {
            continue;
        }
        let mut prev = match ring.last() {
            Some(last) => *last,
            None => continue,
        };
        for &curr in ring {
            let straddles = (curr.y > point.y) != (prev.y > point.y);
            if straddles {
                let t = (point.y - curr.y) / (prev.y - curr.y);
                let cross_x = (prev.x - curr.x).mul_add(t, curr.x);
                if point.x < cross_x {
                    inside = !inside;
                }
            }
            prev = curr;
        }
    }
    inside
}

fn segment_crosses_hatch(from: P2, to: P2, loops: &[Vec<P2>]) -> bool {
    for frac in [0.25, 0.5, 0.75] {
        if point_in_hatch(from.mix(to, frac), loops) {
            return true;
        }
    }
    for ring in loops {
        if ring.len() < 2 {
            continue;
        }
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            if crossing(&(from, to), &(*a, *b)).is_some() {
                return true;
            }
        }
    }
    false
}

fn is_parallel_to_angle(from: P2, to: P2, hatch_turn: f64) -> bool {
    let stem = (to.y - from.y).atan2(to.x - from.x).rem_euclid(PI);
    let hatch = hatch_turn.rem_euclid(PI);
    let diff = (stem - hatch).abs();
    diff.min(PI - diff).to_degrees() <= HATCH_PARALLEL_TOL_DEG
}

fn collect_hatches(items: &[Item]) -> Vec<HatchRegion> {
    items
        .iter()
        .filter_map(|item| {
            let Item::Hatch(hatch) = item else {
                return None;
            };
            let loops: Vec<Vec<P2>> = hatch
                .loops
                .iter()
                .map(|ring| ring.iter().map(|&(p, _)| p).collect())
                .collect();
            let mut angles = vec![hatch.turn];
            if hatch.cross {
                angles.push(hatch.turn + FRAC_PI_2);
            }
            Some(HatchRegion { loops, angles })
        })
        .collect()
}

fn collect_leader_stems(items: &[Item]) -> Vec<(P2, P2)> {
    let mut stems = Vec::new();
    let mut push_lead = |points: &[P2]| {
        if let [from, to, ..] = points
            && from.to(*to) > 1e-6
        {
            stems.push((*from, *to));
        }
    };
    for item in items {
        match item {
            Item::Lead(lead) => push_lead(&lead.points),
            Item::Sign(sign) if sign.name == PART => {
                for lead in &sign.leads {
                    push_lead(&lead.points);
                }
            }
            _ => {}
        }
    }
    stems
}

#[must_use]
pub fn leader_issues(sheet: &Sheet) -> Vec<LeaderIssue> {
    let hatches = collect_hatches(&sheet.items);
    let stems = collect_leader_stems(&sheet.items);
    let mut out = Vec::new();
    for (from, to) in stems {
        let dx = (to.x - from.x).abs();
        let dy = (to.y - from.y).abs();
        let angle_deg = dy.atan2(dx).to_degrees();
        let parallel = hatches.iter().any(|hatch| {
            hatch
                .angles
                .iter()
                .any(|&turn| is_parallel_to_angle(from, to, turn))
                && segment_crosses_hatch(from, to, &hatch.loops)
        });
        if parallel {
            out.push(LeaderIssue {
                kind: LeaderIssueKind::ParallelToHatch,
                angle_deg,
                from,
                to,
            });
        } else if !(LEADER_MIN_DEG - ANGLE_EPS_DEG..=LEADER_MAX_DEG + ANGLE_EPS_DEG)
            .contains(&angle_deg)
        {
            out.push(LeaderIssue {
                kind: LeaderIssueKind::ShallowOrSteep,
                angle_deg,
                from,
                to,
            });
        }
    }
    out
}

#[must_use]
pub fn sheet_audit(sheet: &Sheet, expected: Option<Projection>) -> SheetAudit {
    let bom = bom_audit(sheet);
    let symbol = projection_symbol(sheet);
    let projection_mismatch = match (expected, symbol) {
        (Some(want), Some(got)) if want != got => Some((want, got)),
        _ => None,
    };
    let leader_issues = leader_issues(sheet);
    SheetAudit {
        bom,
        projection_symbol: symbol,
        projection_mismatch,
        leader_issues,
    }
}
