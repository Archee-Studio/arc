use crate::cam::error::CamError;
use crate::cam::turn::offset::{Seg, Spot, offset};
use crate::cam::turn::plan::{BACK, CLEAR, Course, TurnMove, TurnOp};
use crate::cam::turn::tool::{Holder, TurnTool};

const LEAVE: f64 = 0.1;
const STEP: f64 = 0.05;
pub(crate) const MIN_GROOVE_DEPTH: f64 = 0.02;

pub(crate) fn level(line: &[Spot], u: f64) -> f64 {
    let pairs = line.iter().zip(line.iter().skip(1));
    let here = pairs.filter(|(a, b)| a.0 <= u && u <= b.0).map(|(a, b)| {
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

fn height(path: &[Seg], u: f64) -> f64 {
    let mut top = f64::NEG_INFINITY;
    for seg in path.iter().filter(|seg| seg.from.0 <= u + 1e-9 && u <= seg.to.0 + 1e-9) {
        let wide = seg.to.0 - seg.from.0;
        top = top.max(match seg.center {
            _ if wide < 1e-9 => seg.from.1.min(seg.to.1),
            None => seg.at((u - seg.from.0) / wide).1,
            Some(c) => {
                let nose = (seg.from.0 - c.0).hypot(seg.from.1 - c.1);
                c.1 + (nose * nose - (u - c.0) * (u - c.0)).max(0.0).sqrt()
            }
        });
    }
    top
}

fn floor(path: &[Seg], flat: f64, u: f64) -> f64 {
    let (low, high) = (u - flat + 1e-6, u - 1e-6);
    let ends = path.iter().flat_map(|seg| [seg.from.0, seg.to.0]);
    let tops = path.iter().filter_map(|seg| seg.center.map(|c| c.0));
    let inside = ends.chain(tops).filter(|at| *at > low && *at < high);
    let marks = inside.chain([low, high]);
    marks.map(|at| height(path, at)).fold(f64::NEG_INFINITY, f64::max)
}

fn along(from: f64, to: f64, step: f64) -> Vec<f64> {
    let count = ((to - from) / step - 1e-9).ceil().max(1.0);
    let mut out = vec![from];
    let mut at = 1.0;
    while at <= count && to - from > 1e-6 {
        out.push((to - from).mul_add(at / count, from));
        at += 1.0;
    }
    out
}

fn one(course: &Course<'_>, tool: &TurnTool, outer: &[Spot], ends: (f64, f64), path: &[Seg], feed: f64) -> Result<Vec<TurnMove>, CamError> {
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
    if rim - deepest.map(|spot| spot.1).fold(rim, f64::min) > reach_mm {
        return Err(wrong("the groove is deeper than the groove tool reaches"));
    }
    let away = rim + tool.nose_mm + CLEAR;
    let mut moves = Vec::new();
    for u in along(from, to, 0.7 * width_mm) {
        moves.push(TurnMove::Rapid { to: (u, away) });
        let deep = floor(path, flat, u) + LEAVE;
        moves.push(TurnMove::Line { to: (u, deep), feed_mm: feed });
        moves.push(TurnMove::Rapid { to: (u, away) });
    }
    moves.push(TurnMove::Rapid { to: (from, away) });
    let mut run: Vec<Spot> = Vec::new();
    for u in along(from, to, STEP) {
        let spot = (u, floor(path, flat, u));
        if let [.., a, b] = run.as_slice()
            && ((b.0 - a.0) * (spot.1 - a.1) - (b.1 - a.1) * (spot.0 - a.0)).abs() < 1e-9
        {
            let _last = run.pop();
        }
        run.push(spot);
    }
    for spot in run {
        moves.push(TurnMove::Line { to: spot, feed_mm: course.feed(tool, spot.0)? });
    }
    moves.push(TurnMove::Rapid { to: (to, away) });
    Ok(moves)
}

pub(crate) fn groove(course: &Course<'_>, outer: &[Spot]) -> Result<Option<TurnOp>, CamError> {
    let sunk = valleys(&course.line, outer);
    if sunk.is_empty() {
        return Ok(None);
    }
    let tool = course.job.tools.groove;
    let path = offset(&course.long(&course.line), tool.nose_mm);
    let feed = tool.feed_mm.1;
    let home = course.away(&tool) + BACK;
    let mut moves = vec![TurnMove::Rapid { to: (course.start, home) }];
    for ends in sunk {
        moves.push(TurnMove::Rapid { to: (ends.1 - tool.nose_mm, home) });
        moves.extend(one(course, &tool, outer, ends, &path, feed)?);
        moves.push(TurnMove::Rapid { to: (ends.1 - tool.nose_mm, home) });
    }
    moves.push(TurnMove::Rapid { to: (course.start, home) });
    let Holder::Groove { width_mm, .. } = tool.holder else {
        return Ok(None);
    };
    let metal = &course.job.metal;
    let cut = metal.cut(&course.job.lathe, 90.0, metal.rough_m_min, feed, width_mm);
    Ok(Some(TurnOp { name: "GROOVE", tool, cut, leaves_mm: None, moves }))
}
