use std::f64::consts::PI;
use std::fmt::Write as _;

use crate::cam::error::CamError;
use crate::cam::gcode::{EmittedProgram, sanitize_comment, sealed};
use crate::cam::turn::offset::{Seg, Spot};
use crate::cam::turn::plan::{TurnMove, TurnOp, TurnPlan};

fn plain(value: f64) -> f64 {
    if value.abs() < 5e-4 { 0.0 } else { value }
}

struct Tip {
    sign: f64,
    nose: f64,
}

impl Tip {
    fn at(&self, spot: Spot) -> (f64, f64) {
        let across = 2.0 * self.sign * (spot.1 - self.nose);
        (plain(across), plain(-(spot.0 + self.nose)))
    }

    fn arc(&self, from: Spot, to: Spot, center: Spot) -> (&'static str, f64, f64) {
        let (i, k) = (self.sign * (center.1 - from.1), from.0 - center.0);
        let (x, z) = (self.sign * (to.1 - from.1), from.0 - to.0);
        let left = i.mul_add(z, -k * x) > 0.0;
        (if left { "G03" } else { "G02" }, plain(i), plain(k))
    }
}

fn minutes(plan: &TurnPlan, op: &TurnOp, seg: &Seg, feed: f64) -> f64 {
    let count = (seg.length() / 0.5).ceil().max(1.0);
    let mut total = 0.0;
    let mut at = 0.5;
    while at < count {
        let radius = (seg.at(at / count).1 - op.tool.nose_mm).abs().max(1e-6);
        let turns = (op.cut.speed_m_min * 1000.0 / (2.0 * PI * radius)).min(plan.lathe.max_rpm);
        total += seg.length() / count / (feed * turns);
        at += 1.0;
    }
    total
}

pub fn emit_lathe(plan: &TurnPlan, rapid_mm_min: f64) -> Result<EmittedProgram, CamError> {
    if plan.ops.is_empty() {
        return Err(CamError::EmptyToolpath);
    }
    if !rapid_mm_min.is_finite() || rapid_mm_min <= 0.0 {
        return Err(CamError::InvalidCuttingParams {
            field: "rapid_mm_min",
            reason: "must be finite and > 0",
        });
    }
    let mut out = format!("%\nO0001 ({})\nG21 G18 G40 G80 G99 G54\n", sanitize_comment(&plan.name));
    let (mut cut, mut rapid, mut time) = (0.0, 0.0, 0.0);
    for op in &plan.ops {
        let number = op.tool.number;
        let ra_um = op.cut.feed_mm * op.cut.feed_mm / (32.0 * op.tool.nose_mm) * 1000.0;
        let tnrc = match op.tool.holder {
            crate::cam::turn::tool::Holder::Groove { .. } => "G40_TIP0",
            crate::cam::turn::tool::Holder::Bar { .. } => "G41",
            crate::cam::turn::tool::Holder::Outside => "G42",
        };
        let _head = write!(
            out,
            "(OP: {} T{number:02} {}, NOSE R{:.1}, TNRC={tnrc}, FC={:.0}N PC={:.2}KW RA={:.2}UM)\nT{number:02}{number:02}\nG50 S{:.0}\nG96 S{:.0} M03\nM08\n",
            op.name,
            sanitize_comment(op.tool.name),
            op.tool.nose_mm,
            op.cut.force_n,
            op.cut.power_kw,
            ra_um,
            plan.lathe.max_rpm,
            op.cut.speed_m_min,
        );
        if let Some(gc) = op.groove_cycle {
            let _c1 = writeln!(out, "G75 R{:.1}", gc.retract_mm);
            let _c2 = match gc.step_um {
                Some(q_um) => writeln!(
                    out,
                    "G75 X{:.3} Z{:.3} P{} Q{q_um} F{:.3}",
                    gc.x_end_diam_mm, gc.z_end_mm, gc.peck_um, gc.feed_mm
                ),
                None => writeln!(
                    out,
                    "G75 X{:.3} Z{:.3} P{} F{:.3}",
                    gc.x_end_diam_mm, gc.z_end_mm, gc.peck_um, gc.feed_mm
                ),
            };
        }
        let tip = Tip { sign: plan.side.sign(), nose: op.tool.nose_mm };
        let mut from: Option<Spot> = None;
        for step in &op.moves {
            let to = step.to();
            let start = from.unwrap_or(to);
            let (x, z) = tip.at(to);
            if !x.is_finite() || !z.is_finite() {
                return Err(CamError::InvalidOperation {
                    name: op.name.to_owned(),
                    reason: "non-finite coordinate",
                });
            }
            let _line = match step {
                TurnMove::Rapid { .. } => {
                    let far = (to.0 - start.0).hypot(to.1 - start.1);
                    rapid += far;
                    time += far / rapid_mm_min;
                    writeln!(out, "G00 X{x:.3} Z{z:.3}")
                }
                TurnMove::Line { feed_mm, .. } => {
                    let seg = Seg { from: start, to, center: None };
                    cut += seg.length();
                    time += minutes(plan, op, &seg, *feed_mm);
                    writeln!(out, "G01 X{x:.3} Z{z:.3} F{feed_mm:.3}")
                }
                TurnMove::Arc { center, feed_mm, .. } => {
                    let seg = Seg { from: start, to, center: Some(*center) };
                    cut += seg.length();
                    time += minutes(plan, op, &seg, *feed_mm);
                    let (word, i, k) = tip.arc(start, to, *center);
                    writeln!(out, "{word} X{x:.3} Z{z:.3} I{i:.3} K{k:.3} F{feed_mm:.3}")
                }
            };
            from = Some(to);
        }
        out.push_str("G97\nM09\n");
    }
    out.push_str("M05\nM30\n%\n");
    Ok(sealed(out, cut, rapid, time))
}
