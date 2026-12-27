use arc_solid::Outline;

type Corner = (f64, f64);

const SAME: f64 = 1e-6;
const FEW: usize = 4;
const DRAFT_MIN_SLOPE: f64 = 0.015;
const DRAFT_MAX_SLOPE: f64 = 0.18;
const DRAFT_MIN_LEN: f64 = 4.0;
const TENTH_DIAMETER_SCALE: f64 = 20.0;
const CLEAN_DIAMETER_TOL: f64 = 1e-3;
const NOMINAL_DIAMETER_SNAP: f64 = 0.2;

fn pairs(corners: &[Corner]) -> impl Iterator<Item = (Corner, Corner)> + '_ {
    let next = corners.iter().cycle().skip(1);
    corners.iter().copied().zip(next.copied())
}

fn same_corner(a: Corner, b: Corner) -> bool {
    (a.0 - b.0).abs() < SAME && (a.1 - b.1).abs() < SAME
}

fn bevel((a, b): (Corner, Corner)) -> Option<f64> {
    let (along, up) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
    (along > SAME && (along - up).abs() < SAME).then_some(along)
}

fn bevel_end(corners: &[Corner], p: Corner) -> bool {
    pairs(corners)
        .any(|pair| bevel(pair).is_some() && (same_corner(pair.0, p) || same_corner(pair.1, p)))
}

fn shallow_draft((a, b): (Corner, Corner)) -> bool {
    let (along, up) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
    along > SAME && up > SAME && up / along < DRAFT_MAX_SLOPE
}

fn upright(corners: &[Corner], x: f64) -> bool {
    pairs(corners)
        .any(|(a, b)| (a.0 - x).abs() < SAME && (b.0 - x).abs() < SAME && (a.1 - b.1).abs() > SAME)
}

fn anchored(corners: &[Corner], p: Corner) -> bool {
    upright(corners, p.0) || bevel_end(corners, p)
}

fn x_bounds(corners: &[Corner]) -> (f64, f64) {
    corners
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), c| {
            (lo.min(c.0), hi.max(c.0))
        })
}

fn end_face(bounds: (f64, f64), p: Corner) -> bool {
    (p.0 - bounds.0).abs() < SAME || (p.0 - bounds.1).abs() < SAME
}

fn clean_diameter(r: f64) -> bool {
    let tenth = TENTH_DIAMETER_SCALE * r;
    (tenth - tenth.round()).abs() < CLEAN_DIAMETER_TOL
}

fn snap_nominal_radius(r: f64) -> Option<f64> {
    let d = 2.0 * r;
    let nominal = d.round();
    ((d - nominal).abs() <= NOMINAL_DIAMETER_SNAP).then_some(nominal / 2.0)
}

fn vertical_span(corners: &[Corner], p: Corner) -> Option<(f64, f64)> {
    pairs(corners).find_map(|(a, b)| {
        let on_x = (a.0 - b.0).abs() < SAME && (a.1 - b.1).abs() > SAME;
        (on_x && (same_corner(a, p) || same_corner(b, p))).then_some((a.1.min(b.1), a.1.max(b.1)))
    })
}

fn end_face_radius(corners: &[Corner], outline: &Outline, p: Corner) -> Option<f64> {
    if clean_diameter(p.1) {
        return Some(p.1);
    }
    let Some((lo, hi)) = vertical_span(corners, p) else {
        return Some(p.1);
    };
    let upper = (p.1 - hi).abs() < SAME;
    let trimmed_r = outline
        .edges()
        .filter(|edge| {
            edge.round().is_none()
                && (edge.a.0 - p.0).abs() < SAME
                && (edge.b.0 - p.0).abs() < SAME
                && (edge.a.1 - edge.b.1).abs() > SAME
        })
        .find_map(|edge| {
            let (e_lo, e_hi) = (edge.a.1.min(edge.b.1), edge.a.1.max(edge.b.1));
            (e_lo >= lo - SAME && e_hi <= hi + SAME).then_some(if upper { e_hi } else { e_lo })
        })?;
    if (trimmed_r - p.1).abs() <= SAME {
        return Some(p.1);
    }
    let meets_arc = outline.edges().any(|edge| {
        edge.round().is_some()
            && (same_corner(edge.a, (p.0, trimmed_r)) || same_corner(edge.b, (p.0, trimmed_r)))
    });
    if !meets_arc {
        return Some(p.1);
    }
    if clean_diameter(trimmed_r) {
        Some(trimmed_r)
    } else {
        snap_nominal_radius(trimmed_r)
    }
}

struct DraftPick {
    deg: f64,
    a: Corner,
    b: Corner,
    len: f64,
    at_face: bool,
    bevel_free: bool,
}

impl DraftPick {
    fn beats(&self, other: &Self) -> bool {
        if (self.len - other.len).abs() > SAME {
            return self.len > other.len;
        }
        if self.at_face != other.at_face {
            return self.at_face;
        }
        self.bevel_free && !other.bevel_free
    }
}

pub(super) fn drafts(corners: &[Corner]) -> Vec<(f64, Corner, Corner)> {
    let bounds = x_bounds(corners);
    let mut picked: Vec<DraftPick> = Vec::new();
    for (raw_a, raw_b) in pairs(corners) {
        let (along, up) = ((raw_b.0 - raw_a.0).abs(), (raw_b.1 - raw_a.1).abs());
        let len = along.hypot(up);
        if along <= SAME || len < DRAFT_MIN_LEN {
            continue;
        }
        let slope = up / along;
        if slope <= DRAFT_MIN_SLOPE || slope >= DRAFT_MAX_SLOPE {
            continue;
        }
        let deg = (slope.atan().to_degrees() * 10.0).round() / 10.0;
        let a_outer = end_face(bounds, raw_a);
        let b_outer = end_face(bounds, raw_b);
        let (a, b) = if b_outer && !a_outer {
            (raw_b, raw_a)
        } else {
            (raw_a, raw_b)
        };
        let candidate = DraftPick {
            deg,
            a,
            b,
            len,
            at_face: a_outer || b_outer,
            bevel_free: !bevel_end(corners, a) && !bevel_end(corners, b),
        };
        match picked
            .iter_mut()
            .find(|known| (known.deg - deg).abs() <= SAME)
        {
            Some(known) if candidate.beats(known) => *known = candidate,
            Some(_) => {}
            None => picked.push(candidate),
        }
    }
    picked
        .into_iter()
        .map(|pick| (pick.deg, pick.a, pick.b))
        .collect()
}

pub(super) fn bevels(corners: &[Corner]) -> Vec<(f64, Corner)> {
    let middle = |(a, b): (Corner, Corner)| (f64::midpoint(a.0, b.0), f64::midpoint(a.1, b.1));
    pairs(corners)
        .filter_map(|pair| Some((bevel(pair)?, middle(pair))))
        .collect()
}

fn solid_thickness(corners: &[Corner], x: f64) -> f64 {
    let mut ys: Vec<f64> = pairs(corners)
        .filter_map(|(a, b)| {
            let spans = (a.0 <= x && x < b.0) || (b.0 <= x && x < a.0);
            spans.then(|| {
                let t = (x - a.0) / (b.0 - a.0);
                t.mul_add(b.1 - a.1, a.1)
            })
        })
        .collect();
    ys.sort_by(f64::total_cmp);
    ys.as_chunks::<2>().0.iter().map(|[a, b]| b - a).sum()
}

fn paired_recess(corners: &[Corner], all: &[f64]) -> Option<Vec<(f64, f64)>> {
    let (low, high) = (*all.first()?, *all.last()?);
    for window in all.windows(4) {
        let &[face_l, in_l, in_r, face_r] = window else {
            continue;
        };
        let (depth_l, depth_r) = (in_l - face_l, face_r - in_r);
        if (depth_l - depth_r).abs() >= SAME {
            continue;
        }
        let thick_l = solid_thickness(corners, f64::midpoint(face_l, in_l));
        let thick_m = solid_thickness(corners, f64::midpoint(in_l, in_r));
        let thick_r = solid_thickness(corners, f64::midpoint(in_r, face_r));
        let recessed = (thick_l < thick_m - SAME && thick_r < thick_m - SAME)
            || (thick_l > thick_m + SAME && thick_r > thick_m + SAME);
        if !recessed {
            continue;
        }
        let mut out = vec![(face_l, in_l), (in_r, face_r)];
        if face_l > low + SAME || face_r < high - SAME {
            out.push((face_l, face_r));
        }
        out.push((low, high));
        return Some(out);
    }
    None
}

fn axial_stops(corners: &[Corner]) -> Vec<f64> {
    let blunt: Vec<f64> = pairs(corners)
        .filter(|pair| bevel(*pair).is_some())
        .map(
            |(a, b)| match (upright(corners, a.0), upright(corners, b.0)) {
                (true, false) => b.0,
                (false, true) => a.0,
                _ if a.1 > b.1 => a.0,
                _ => b.0,
            },
        )
        .collect();
    let mut all: Vec<f64> = corners.iter().map(|corner| corner.0).collect();
    all.sort_by(f64::total_cmp);
    all.dedup_by(|a, b| (*a - *b).abs() < SAME);
    all.retain(|x| upright(corners, *x) || !blunt.iter().any(|known| (known - x).abs() < SAME));
    all
}

pub(super) fn recess_spans(corners: &[Corner]) -> Option<Vec<(f64, f64)>> {
    let all = axial_stops(corners);
    (all.len() <= FEW + 1)
        .then(|| paired_recess(corners, &all))
        .flatten()
}

pub(super) fn lengths(corners: &[Corner]) -> Vec<(f64, f64)> {
    let all = axial_stops(corners);
    let (Some(&low), Some(&high)) = (all.first(), all.last()) else {
        return Vec::new();
    };
    if all.len() <= FEW + 1 {
        if let Some(recessed) = paired_recess(corners, &all) {
            return recessed;
        }
        return all.iter().skip(1).map(|x| (low, *x)).collect();
    }
    let chain = all.windows(2).filter_map(|pair| match *pair {
        [a, b] => Some((a, b)),
        _ => None,
    });
    chain.chain([(low, high)]).collect()
}

pub(super) fn rounds(corners: &[Corner], outline: &Outline) -> Vec<(Corner, f64, bool)> {
    let shape = Outline::polygon(corners);
    let mut out: Vec<(Corner, f64, bool)> = Vec::new();
    for (a, b) in pairs(corners) {
        let flat = (a.1 - b.1).abs() < SAME && (a.0 - b.0).abs() > SAME;
        if !flat || a.1 < SAME {
            continue;
        }
        let x = f64::midpoint(a.0, b.0);
        let inner = shape.contains(x, a.1 + 1e-5) && !shape.contains(x, a.1 - 1e-5);
        let ends = (a.0.min(b.0), a.0.max(b.0));
        let same = |known: &(Corner, f64, bool)| (known.1 - a.1).abs() < SAME && known.2 == inner;
        match out.iter_mut().find(|known| same(known)) {
            Some(known) if known.0.1 - known.0.0 < ends.1 - ends.0 => known.0 = ends,
            Some(_) => {}
            None => out.push((ends, a.1, inner)),
        }
    }
    let bounds = x_bounds(corners);
    let mut tips: Vec<Corner> = Vec::new();
    for pair in pairs(corners) {
        let (a, b) = pair;
        if bevel(pair).is_some() || (a.0 - b.0).abs() <= SAME || (a.1 - b.1).abs() <= SAME {
            continue;
        }
        if shallow_draft(pair) {
            for p in [a, b] {
                if !anchored(corners, p) {
                    continue;
                }
                if clean_diameter(p.1) {
                    tips.push(p);
                } else if end_face(bounds, p)
                    && let Some(r) = end_face_radius(corners, outline, p)
                {
                    tips.push((p.0, r));
                }
            }
        } else {
            tips.push(a);
            tips.push(b);
        }
    }
    for (x, r) in tips {
        if r > SAME && out.iter().all(|known| (known.1 - r).abs() > SAME) {
            out.push(((x - 0.01, x + 0.01), r, false));
        }
    }
    out
}

#[cfg(test)]
#[path = "steps.test.rs"]
mod tests;
