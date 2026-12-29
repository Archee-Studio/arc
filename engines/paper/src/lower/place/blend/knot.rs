use std::f64::consts::FRAC_PI_8;

use arc_kernel::solid::{FeatureKind, Trim, V3};

use super::cut::{Size, Stop, Strip, spun};
use super::edge::End;

const SAME: f64 = 1e-3;
const OVER: f64 = 0.02;

#[derive(Clone, Copy)]
struct Tip<'s> {
    strip: &'s Strip,
    at: V3,
    out: V3,
    stop: Stop,
    faces: [(V3, V3); 2],
}

fn tips(strips: &[Strip]) -> Vec<Tip<'_>> {
    let open = strips.iter().filter(|strip| !strip.run.full);
    open.flat_map(|strip| {
        End::BOTH.into_iter().zip(strip.stops).map(|(end, stop)| {
            let run = &strip.run;
            let (at, out) = run.tip(end);
            let (t, _) = run.end(end);
            let wedge = &run.corner.wedge;
            let sides = [(wedge.a, wedge.toward.0), (wedge.b, wedge.toward.1)];
            let faces = sides.map(|(elem, way)| {
                let inner = elem.inner(wedge.k, wedge.into);
                (run.edge.way(t, inner), run.edge.way(t, way))
            });
            Tip {
                strip,
                at,
                out,
                stop,
                faces,
            }
        })
    })
    .collect()
}

fn square(a: V3, b: V3) -> bool {
    a.dot(b).abs() < 1e-6
}

fn fan(one: &Tip<'_>, two: &Tip<'_>, kind: FeatureKind) -> Option<Trim> {
    if one.stop != Stop::Wall || two.stop != Stop::Wall {
        return None;
    }
    let (first, second) = (one.faces.iter().enumerate(), two.faces);
    let shared = first.flat_map(|(index, face)| {
        second
            .iter()
            .filter(move |other| other.0.dot(face.0) > 1.0 - 1e-6)
            .map(move |other| (index, *face, *other))
    });
    let mut shared = shared.filter(|(_, face, _)| {
        let upright = |tip: &Tip<'_>| {
            let [a, b] = tip.faces;
            square(tip.out, face.0) && square(a.0, b.0)
        };
        upright(one) && upright(two)
    });
    let (index, face, other) = shared.next()?;
    let strip = one.strip;
    let k = strip.run.corner.wedge.k;
    let size = |foot: (f64, f64)| (foot.0 - k.0).hypot(foot.1 - k.1);
    let (along, deep) = if index == 0 {
        (size(strip.feet.a), size(strip.feet.b))
    } else {
        (size(strip.feet.b), size(strip.feet.a))
    };
    let bulge = if strip.feet.bulge.abs() > 0.0 {
        FRAC_PI_8.tan()
    } else {
        0.0
    };
    let over = OVER.min(0.1 * along);
    let points = [
        ((-over, along), 0.0),
        ((0.0, along), bulge),
        ((deep, 0.0), 0.0),
        ((-over, 0.0), 0.0),
    ];
    spun(one.at, face.0, (face.1, other.1), &points, kind)
}

fn ball(tips: [&Tip<'_>; 3], r: f64, kind: FeatureKind) -> Option<Trim> {
    if tips.iter().any(|tip| !matches!(tip.stop, Stop::Free(_))) {
        return None;
    }
    let mut normals: Vec<V3> = Vec::new();
    for (normal, _) in tips.iter().flat_map(|tip| tip.faces) {
        if !normals.iter().any(|known| known.dot(normal) > 1.0 - 1e-6) {
            normals.push(normal);
        }
    }
    let &[a, b, c] = normals.as_slice() else {
        return None;
    };
    let turns = [(a, b, c), (b, c, a), (c, a, b)];
    let (axis, one, two) = turns
        .into_iter()
        .find(|(axis, one, two)| square(*axis, *one) && square(*axis, *two))?;
    let level = (one + two) * (r / (1.0 + one.dot(two)));
    let at = tips.first()?.at + axis * r + level;
    let over = OVER.min(0.05 * r);
    let points = [
        ((0.0, r + over), 0.0),
        ((0.0, r), -FRAC_PI_8.tan()),
        ((r, 0.0), 0.0),
        ((r + over, 0.0), 0.0),
        ((r + over, r + over), 0.0),
    ];
    spun(at, -axis, (-one, -two), &points, kind)
}

pub(super) fn knots(strips: &[Strip], size: Size, kind: FeatureKind) -> Vec<(Trim, V3, bool)> {
    let tips = tips(strips);
    let mut out = Vec::new();
    let meets = |a: &Tip<'_>, b: &Tip<'_>| {
        (a.at - b.at).size() < SAME
            && a.strip.run.corner.hollow == b.strip.run.corner.hollow
            && a.out.cross(b.out).size() > 1e-3
    };
    for (index, one) in tips.iter().enumerate() {
        let rest = tips.get(index + 1..).unwrap_or_default();
        for (step, two) in rest.iter().enumerate().filter(|(_, two)| meets(one, two)) {
            let hollow = one.strip.run.corner.hollow;
            out.extend(fan(one, two, kind).map(|trim| (trim, one.at, hollow)));
            let Size::Round(r) = size else { continue };
            let more = rest.get(step + 1..).unwrap_or_default();
            let third = more.iter().find(|up| meets(one, up) && meets(two, up));
            let found = third.and_then(|up| ball([one, two, up], r, kind));
            out.extend(found.map(|trim| (trim, one.at, hollow)));
        }
    }
    out
}
