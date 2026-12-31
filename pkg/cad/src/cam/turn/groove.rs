use crate::cam::error::CamError;
use crate::cam::turn::offset::Spot;
use crate::cam::turn::plan::{BACK, CLEAR, Course, GrooveCycle, TurnMove, TurnOp};
use crate::cam::turn::tool::{Holder, TurnTool};

const LEAVE: f64 = 0.1;
const STEP: f64 = 0.05;
const WALL_EPS: f64 = 1e-3;
const JUMP_RETRACT: f64 = 0.25;
pub(crate) const MIN_GROOVE_DEPTH: f64 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UndercutDin509 {
    pub r_mm: f64,
    pub t1_mm: f64,
    pub f_mm: f64,
    pub t2_mm: f64,
}

#[must_use]
pub fn din509_relief(diameter_mm: f64) -> Option<UndercutDin509> {
    if !diameter_mm.is_finite() || diameter_mm <= 10.0 {
        return None;
    }
    if diameter_mm <= 18.0 {
        Some(UndercutDin509 { r_mm: 0.6, t1_mm: 0.2, f_mm: 2.0, t2_mm: 0.0 })
    } else if diameter_mm <= 80.0 {
        Some(UndercutDin509 { r_mm: 0.8, t1_mm: 0.3, f_mm: 2.5, t2_mm: 0.2 })
    } else {
        Some(UndercutDin509 { r_mm: 1.2, t1_mm: 0.4, f_mm: 4.0, t2_mm: 0.3 })
    }
}

pub(crate) fn level(line: &[Spot], u: f64) -> f64 {
    let pairs = line.iter().zip(line.iter().skip(1));
    let here = pairs.filter(|(a, b)| a.0 <= u + 1e-9 && u <= b.0 + 1e-9).map(|(a, b)| {
        if b.0 - a.0 < 1e-9 {
            a.1.max(b.1)
        } else {
            (b.1 - a.1).mul_add((u - a.0) / (b.0 - a.0), a.1)
        }
    });
    here.fold(f64::NEG_INFINITY, f64::max)
}

pub(crate) fn valleys(line: &[Spot], outer: &[Spot]) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (a, b) in line.iter().zip(line.iter().skip(1)) {
        let u = f64::midpoint(a.0, b.0);
        let deep = level(outer, u) - f64::midpoint(a.1, b.1);
        if b.0 - a.0 < 1e-9 || deep < MIN_GROOVE_DEPTH {
            continue;
        }
        match out.last_mut() {
            Some(last) if (last.1 - a.0).abs() < 1e-6 => last.1 = b.0,
            _ => out.push((a.0, b.0)),
        }
    }
    out
}

fn eval_arc_zone(y_at: impl Fn(f64) -> f64, slope: f64, r: f64, t_lo: f64, t_hi: f64, shift: f64) -> f64 {
    let score = |t: f64| y_at(t + shift) + (r * r - t * t).max(0.0).sqrt();
    let mut best = score(t_lo).max(score(t_hi));
    let t_star = slope * r / (1.0 + slope * slope).sqrt();
    if t_star > t_lo && t_star < t_hi {
        best = best.max(score(t_star));
    }
    best
}

pub(crate) fn minkowski_floor(raw: &[Spot], tool: &TurnTool, u: f64) -> f64 {
    let flat = tool.flat_mm();
    let r = tool.nose_mm;
    let xi_min = -flat - r;
    let xi_max = r;
    let mut best = f64::NEG_INFINITY;
    for (a, b) in raw.iter().zip(raw.iter().skip(1)) {
        let x0 = a.0 - u;
        let x1 = b.0 - u;
        if x1 < xi_min - 1e-9 || x0 > xi_max + 1e-9 {
            continue;
        }
        if x1 - x0 < 1e-9 {
            if let Some(edge) = tool.edge_at(x0.clamp(xi_min, xi_max)) {
                best = best.max(a.1.max(b.1) - edge);
            }
            continue;
        }
        let slope = (b.1 - a.1) / (x1 - x0);
        let y_at = |xi: f64| slope.mul_add(xi - x0, a.1);
        let l0 = x0.max(xi_min);
        let l1 = x1.min(-flat);
        if l0 <= l1 + 1e-12 {
            let t0 = (l0 + flat).clamp(-r, 0.0);
            let t1 = (l1 + flat).clamp(-r, 0.0);
            best = best.max(eval_arc_zone(y_at, slope, r, t0, t1, -flat));
        }
        let f0 = x0.max(-flat);
        let f1 = x1.min(0.0);
        if f0 <= f1 + 1e-12 {
            best = best.max(y_at(f0) + r).max(y_at(f1) + r);
        }
        let r0 = x0.max(0.0);
        let r1 = x1.min(xi_max);
        if r0 <= r1 + 1e-12 {
            best = best.max(eval_arc_zone(y_at, slope, r, r0.clamp(0.0, r), r1.clamp(0.0, r), 0.0));
        }
    }
    best
}

fn select_blade(base: TurnTool, width_avail: f64, depth: f64) -> Option<TurnTool> {
    let fits = |t: &TurnTool| {
        if let Holder::Groove { width_mm, reach_mm } = t.holder {
            let span = t.flat_mm() + t.nose_mm;
            span <= width_avail + 1e-6 && depth <= reach_mm + 1e-6 && width_mm > 0.0
        } else {
            false
        }
    };
    if fits(&base) {
        return Some(base);
    }
    const WIDTHS: [(f64, f64, f64); 4] = [
        (3.0, 0.2, 15.0),
        (2.0, 0.2, 15.0),
        (1.3, 0.1, 12.0),
        (0.8, 0.1, 8.0),
    ];
    for (width_mm, nose_mm, reach_mm) in WIDTHS {
        let name = if width_mm >= 3.0 {
            "Groove insert 3 mm, corner 0.2"
        } else if width_mm >= 2.0 {
            "Groove insert 2 mm, corner 0.2"
        } else if width_mm >= 1.3 {
            "Groove insert 1.3 mm, corner 0.1"
        } else {
            "Groove insert 0.8 mm, corner 0.1"
        };
        let cand = TurnTool {
            holder: Holder::Groove { width_mm, reach_mm },
            nose_mm,
            edge_mm: width_mm,
            max_depth_mm: width_mm,
            name,
            feed_mm: if width_mm < 1.5 { (0.03, 0.08) } else { base.feed_mm },
            ..base
        };
        if fits(&cand) {
            return Some(cand);
        }
    }
    None
}

fn center_out_positions(from: f64, to: f64, step: f64) -> Vec<f64> {
    if to - from <= 1e-6 {
        return vec![from];
    }
    let mid = f64::midpoint(from, to);
    let mut out = vec![mid];
    let mut k = 1.0_f64;
    loop {
        let left = mid - k * step;
        let right = mid + k * step;
        let mut added = false;
        if left > from + 1e-6 {
            out.push(left);
            added = true;
        }
        if right < to - 1e-6 {
            out.push(right);
            added = true;
        }
        if !added {
            break;
        }
        k += 1.0;
    }
    out.push(from);
    out.push(to);
    out
}

fn finish_stations(raw: &[Spot], tool: &TurnTool, from: f64, to: f64) -> Vec<f64> {
    let flat = tool.flat_mm();
    let r = tool.nose_mm;
    let count = ((to - from) / STEP - 1e-9).ceil().max(1.0);
    let mut marks = vec![from, to];
    let mut at = 1.0;
    while at < count && to - from > 1e-6 {
        marks.push((to - from).mul_add(at / count, from));
        at += 1.0;
    }
    for (a, b) in raw.iter().zip(raw.iter().skip(1)) {
        if (b.0 - a.0).abs() < 1e-6 && (b.1 - a.1).abs() > 0.05 {
            let x = a.0;
            for cand in [
                x + flat + r,
                x + flat + r + WALL_EPS,
                x - r - WALL_EPS,
                x - r,
            ] {
                if cand > from && cand < to {
                    marks.push(cand);
                }
            }
            for d in [0.001, 0.003, 0.007, 0.015, 0.03, 0.06, 0.1, 0.15, 0.2] {
                for cand in [x + flat + r - d, x - r + d] {
                    if cand > from && cand < to {
                        marks.push(cand);
                    }
                }
            }
        }
    }
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|x, y| (*x - *y).abs() < 1e-4);
    marks
}

fn micron_u32(mm: f64) -> u32 {
    let um = (mm.max(0.05) * 1000.0).round();
    if !um.is_finite() {
        return 50;
    }
    let text = format!("{um:.0}");
    text.parse::<u32>().unwrap_or(1000)
}

fn one(
    course: &Course<'_>,
    tool: &TurnTool,
    raw: &[Spot],
    outer: &[Spot],
    ends: (f64, f64),
    feed: f64,
) -> Result<(Vec<TurnMove>, Option<GrooveCycle>), CamError> {
    let wrong = |reason: &'static str| CamError::InvalidOperation {
        name: course.job.name.clone(),
        reason,
    };
    let Holder::Groove { width_mm, reach_mm } = tool.holder else {
        return Err(wrong("a groove needs a groove tool"));
    };
    let flat = tool.flat_mm();
    let (from, to) = (ends.0 + flat + tool.nose_mm, ends.1 - tool.nose_mm);
    if from > to + 1e-6 {
        return Err(wrong("the groove is narrower than the groove tool"));
    }
    let rim = level(outer, ends.0).max(level(outer, ends.1));
    let deepest = course.line.iter().filter(|spot| spot.0 >= ends.0 && spot.0 <= ends.1);
    let min_y = deepest.map(|spot| spot.1).fold(rim, f64::min);
    let depth = rim - min_y;
    if depth > reach_mm + 1e-6 {
        return Err(wrong("the groove is deeper than the groove tool reaches"));
    }
    let away = rim + tool.nose_mm + CLEAR;
    let mut moves = Vec::new();
    let step_z = 0.7 * width_mm;
    let mut rough_u = center_out_positions(from, to, step_z);
    for (a, b) in raw.iter().zip(raw.iter().skip(1)) {
        if (b.0 - a.0).abs() < 1e-6 && (b.1 - a.1).abs() > 0.05 {
            for cand in [a.0 + flat + tool.nose_mm + WALL_EPS, a.0 - tool.nose_mm - WALL_EPS] {
                if cand > from && cand < to && rough_u.iter().all(|x| (*x - cand).abs() > 0.05) {
                    rough_u.push(cand);
                }
            }
        }
    }
    for u in rough_u {
        let deep = minkowski_floor(raw, tool, u) + LEAVE;
        if deep >= away - 1e-4 {
            continue;
        }
        moves.push(TurnMove::Rapid { to: (u, away) });
        moves.push(TurnMove::Line { to: (u, deep), feed_mm: feed });
        moves.push(TurnMove::Rapid { to: (u, away) });
    }
    let stations = finish_stations(raw, tool, from, to);
    let mut prev: Option<Spot> = None;
    for u in stations {
        let y = minkowski_floor(raw, tool, u);
        if !y.is_finite() {
            continue;
        }
        let spot = (u, y);
        match prev {
            None => {
                moves.push(TurnMove::Rapid { to: (u, away) });
                moves.push(TurnMove::Line { to: spot, feed_mm: course.feed(tool, u)? });
            }
            Some(p) => {
                let steep_jump = (y - p.1).abs() > JUMP_RETRACT && (u - p.0).abs() < 0.1;
                if steep_jump {
                    moves.push(TurnMove::Rapid { to: (p.0, away) });
                    moves.push(TurnMove::Rapid { to: (u, away) });
                    moves.push(TurnMove::Line { to: spot, feed_mm: course.feed(tool, u)? });
                } else {
                    moves.push(TurnMove::Line { to: spot, feed_mm: course.feed(tool, u)? });
                }
            }
        }
        prev = Some(spot);
    }
    if let Some(last) = prev {
        moves.push(TurnMove::Rapid { to: (last.0, away) });
    }
    let use_g75 = depth > 2.0 * width_mm || course.job.metal.kc11_n_mm2 >= 1700.0;
    let cycle = use_g75.then(|| {
        let peck_mm = (0.5 * width_mm).max(0.5);
        let q = (to - from > 0.05).then(|| micron_u32(step_z));
        GrooveCycle {
            retract_mm: 1.0,
            x_end_diam_mm: 2.0 * min_y,
            z_end_mm: -(to + tool.nose_mm),
            peck_um: micron_u32(peck_mm),
            step_um: q,
            feed_mm: feed,
        }
    });
    Ok((moves, cycle))
}

pub(crate) fn groove(course: &Course<'_>, outer: &[Spot]) -> Result<Option<TurnOp>, CamError> {
    let sunk = valleys(&course.line, outer);
    if sunk.is_empty() {
        return Ok(None);
    }
    let raw = course.long(&course.line);
    let mut chosen = course.job.tools.groove;
    for &ends in &sunk {
        let rim = level(outer, ends.0).max(level(outer, ends.1));
        let min_y = course
            .line
            .iter()
            .filter(|s| s.0 >= ends.0 && s.0 <= ends.1)
            .map(|s| s.1)
            .fold(rim, f64::min);
        let width_avail = (ends.1 - ends.0).max(0.0);
        if let Some(blade) = select_blade(chosen, width_avail, rim - min_y) {
            chosen = blade;
        }
    }
    let feed = chosen.feed_mm.1;
    let home = course.away(&chosen) + BACK;
    let mut moves = vec![TurnMove::Rapid { to: (course.start, home) }];
    let mut cycle = None;
    for ends in sunk {
        let entry = (ends.1 - chosen.nose_mm).max(ends.0 + chosen.flat_mm() + chosen.nose_mm);
        moves.push(TurnMove::Rapid { to: (entry, home) });
        let (op_moves, op_cycle) = one(course, &chosen, &raw, outer, ends, feed)?;
        if cycle.is_none() {
            cycle = op_cycle;
        }
        moves.extend(op_moves);
        moves.push(TurnMove::Rapid { to: (entry, home) });
    }
    moves.push(TurnMove::Rapid { to: (course.start, home) });
    let Holder::Groove { width_mm, .. } = chosen.holder else {
        return Ok(None);
    };
    let metal = &course.job.metal;
    let cut = metal.cut(&course.job.lathe, 90.0, metal.rough_m_min, feed, width_mm);
    Ok(Some(TurnOp {
        name: "GROOVE",
        tool: chosen,
        cut,
        leaves_mm: None,
        groove_cycle: cycle,
        moves,
    }))
}
