use std::f64::consts::TAU;

pub(crate) use crate::layout::check::clash::Plate;
pub(crate) use crate::ink::angle::Angle;
pub(crate) use crate::ink::flat::{P2, Path2};
pub(crate) use crate::ink::paper::{ARROW, Item, TEXT, wide};
use crate::layout::marks::{Frame, Size};

const TOUCH: f64 = 1.4;
const SHALLOW: f64 = 0.35;

fn cost(angle: &Angle, taken: &[P2]) -> f64 {
    let words = angle.words();
    let width = wide(&words.text, TEXT) / 2.0 + 1.0;
    let plate = Plate::new(&words);
    let mut sum = 0.0;
    for p in taken {
        if plate.holds(*p, 1.2) {
            sum += 4.0;
        }
    }
    let outside = angle.r * angle.sweep < 3.0 * ARROW;
    let tail = if outside { 1.5 * ARROW / angle.r } else { 0.0 };
    let span = angle.sweep + 2.0 * tail;
    let start = angle.from - tail;
    for item in angle.parts() {
        let Item::Stroke(stroke) = item else { continue };
        if matches!(stroke.path, Path2::Line(..)) {
            continue;
        }
        let long = stroke.path.length().max(1.0);
        let near = taken.iter().filter(|p| {
            let off = (angle.center.to(**p) - angle.r).abs() < TOUCH;
            let turn = (p.y - angle.center.y).atan2(p.x - angle.center.x);
            off && (turn - start).rem_euclid(TAU) < span
        });
        sum += near.fold(0.0, |sum, _| sum + 1.0) * 10.0 / (long + width);
        break;
    }
    sum
}

pub(crate) fn seat(frame: &Frame, size: &Size, taken: &[P2]) -> Option<Item> {
    let Size::Angle {
        center,
        arms,
        starts,
        label,
    } = size
    else {
        return None;
    };
    let center = frame.flat(*center);
    let turn = |p| {
        let p = frame.flat(p);
        (p.y - center.y).atan2(p.x - center.x)
    };
    let (one, two) = (turn(arms.0), turn(arms.1));
    let ahead = (two - one).rem_euclid(TAU);
    let (from, sweep, starts) = if ahead <= TAU / 2.0 + 1e-6 {
        (one, ahead, *starts)
    } else {
        (two, TAU - ahead, (starts.1, starts.0))
    };
    let starts = (starts.0 * frame.scale, starts.1 * frame.scale);
    let out = starts.0.max(starts.1);
    let shallow = sweep > 1e-3 && sweep < SHALLOW;
    let wanted = if shallow { out + 16.0 } else { out + 9.0 };
    let mut best: Option<(f64, Angle)> = None;
    let mut r = if shallow {
        (out + 12.0).max(10.0)
    } else {
        10.0
    };
    while r < out + 60.0 {
        let angle = Angle {
            center,
            from,
            sweep,
            r,
            starts,
            label: label.clone(),
            long: None,
            spot: None,
            layer: None,
        };
        let cost = 0.12f64.mul_add((r - wanted).abs(), cost(&angle, taken));
        if best.as_ref().is_none_or(|(known, _)| cost < *known - 1e-9) {
            best = Some((cost, angle));
        }
        r += 2.0;
    }
    best.map(|(_, angle)| Item::Angle(angle))
}
