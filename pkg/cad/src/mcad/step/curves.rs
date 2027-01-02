use std::f64::consts::TAU;

use arc_kernel::solid::V3;

use crate::mcad::num::parse_finite_f64;
use crate::mcad::step::parse::{split_top_level_csv, strip_parens};
use crate::mcad::step::read_env::{parse_ref_list, parse_usize_list, Frame3};

const CIRCLE_SEGMENTS: usize = 64;
const MAX_BSPLINE_SAMPLES: usize = 256;

pub(crate) fn parse_f64_list(raw: &str, ctx: &'static str) -> Option<Vec<f64>> {
    let inner = strip_parens(raw)?;
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for item in split_top_level_csv(trimmed).ok()? {
        out.push(parse_finite_f64(&item, ctx).ok()?);
    }
    Some(out)
}

pub(crate) fn expand_knots(mults: &[usize], knots: &[f64]) -> Option<Vec<f64>> {
    if mults.len() != knots.len() || mults.is_empty() {
        return None;
    }
    let total: usize = mults.iter().copied().sum();
    if total > 4096 {
        return None;
    }
    let mut out = Vec::with_capacity(total);
    for (&m, &k) in mults.iter().zip(knots) {
        for _ in 0..m {
            out.push(k);
        }
    }
    Some(out)
}

pub(crate) fn find_span(n: usize, p: usize, t: f64, knots: &[f64]) -> usize {
    let last_k = knots.get(n).copied().unwrap_or(1.0);
    if t >= last_k {
        return n.saturating_sub(1);
    }
    let first_k = knots.get(p).copied().unwrap_or(0.0);
    if t <= first_k {
        return p;
    }
    let mut low = p;
    let mut high = n;
    let mut mid = (low + high) / 2;
    for _ in 0..64 {
        let km = knots.get(mid).copied().unwrap_or(0.0);
        let km1 = knots.get(mid + 1).copied().unwrap_or(km);
        if t >= km && t < km1 {
            return mid;
        }
        if t < km {
            high = mid;
        } else {
            low = mid;
        }
        mid = (low + high) / 2;
    }
    mid
}

pub(crate) fn basis_funs_into(span: usize, t: f64, p: usize, knots: &[f64], n: &mut [f64], left: &mut [f64], right: &mut [f64]) {
    if let Some(slot) = n.get_mut(0) {
        *slot = 1.0;
    }
    for j in 1..=p {
        let uj_l = knots.get(span.saturating_add(1).saturating_sub(j)).copied().unwrap_or(0.0);
        let uj_r = knots.get(span.saturating_add(j)).copied().unwrap_or(1.0);
        if let Some(slot) = left.get_mut(j) {
            *slot = t - uj_l;
        }
        if let Some(slot) = right.get_mut(j) {
            *slot = uj_r - t;
        }
        let mut saved = 0.0_f64;
        for r in 0..j {
            let rr = right.get(r + 1).copied().unwrap_or(0.0);
            let lr = left.get(j - r).copied().unwrap_or(0.0);
            let denom = rr + lr;
            let nr = n.get(r).copied().unwrap_or(0.0);
            let temp = if denom.abs() > 1e-18 { nr / denom } else { 0.0 };
            if let Some(slot) = n.get_mut(r) {
                *slot = saved + rr * temp;
            }
            saved = lr * temp;
        }
        if let Some(slot) = n.get_mut(j) {
            *slot = saved;
        }
    }
}

pub(crate) fn eval_at(
    degree: usize,
    cps: &[V3],
    weights: Option<&[f64]>,
    knots: &[f64],
    t: f64,
) -> Option<V3> {
    let n = cps.len();
    let span = find_span(n, degree, t, knots);
    let mut n_buf = [0.0_f64; 17];
    let mut l_buf = [0.0_f64; 17];
    let mut r_buf = [0.0_f64; 17];
    let mut n_vec;
    let mut l_vec;
    let mut r_vec;
    let basis: &[f64] = if degree <= 16 {
        let len = degree + 1;
        if let (Some(nb), Some(lb), Some(rb)) = (n_buf.get_mut(..len), l_buf.get_mut(..len), r_buf.get_mut(..len)) {
            basis_funs_into(span, t, degree, knots, nb, lb, rb);
        }
        n_buf.get(..len)?
    } else {
        n_vec = vec![0.0_f64; degree + 1];
        l_vec = vec![0.0_f64; degree + 1];
        r_vec = vec![0.0_f64; degree + 1];
        basis_funs_into(span, t, degree, knots, &mut n_vec, &mut l_vec, &mut r_vec);
        &n_vec
    };
    let mut acc = V3::default();
    let mut w_sum = 0.0_f64;
    for (j, &nj) in basis.iter().enumerate() {
        let idx = span.saturating_sub(degree).saturating_add(j);
        let cp = cps.get(idx).copied()?;
        let w = weights.and_then(|ws| ws.get(idx).copied()).unwrap_or(1.0);
        let bw = nj * w;
        acc = acc + cp * bw;
        w_sum += bw;
    }
    if w_sum.abs() <= 1e-18 || !w_sum.is_finite() {
        return None;
    }
    let pt = acc * (1.0 / w_sum);
    (pt.x.is_finite() && pt.y.is_finite() && pt.z.is_finite()).then_some(pt)
}

pub(crate) fn eval_bspline_curve_trimmed(
    degree: usize,
    cps: &[V3],
    weights: Option<&[f64]>,
    mults: &[usize],
    knots_unique: &[f64],
    trim: Option<(V3, V3)>,
) -> Option<Vec<V3>> {
    if cps.len() < 2 || degree == 0 || cps.len() < degree + 1 {
        return None;
    }
    let knots = expand_knots(mults, knots_unique)?;
    if knots.len() != cps.len() + degree + 1 {
        return None;
    }
    let t_start = knots.get(degree).copied()?;
    let t_end = knots.get(cps.len()).copied()?;
    let t_len = t_end - t_start;
    if t_len <= 1e-12 {
        return None;
    }
    let c0 = eval_at(degree, cps, weights, &knots, t_start)?;
    let c1 = eval_at(degree, cps, weights, &knots, t_end)?;
    let needs_trim = trim.is_some_and(|(p0, p1)| (p0 - c0).size().max((p1 - c1).size()) > 1e-3);
    let project_t = |target: V3| -> f64 {
        let n = 128_u32;
        let mut best_t = t_start;
        let mut best_d2 = f64::INFINITY;
        for k in 0..=n {
            let t = t_start + t_len * (f64::from(k) / f64::from(n));
            if let Some(q) = eval_at(degree, cps, weights, &knots, t) {
                let d = q - target;
                let d2 = d.dot(d);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_t = t;
                }
            }
        }
        let mut step = t_len / f64::from(n);
        for _ in 0..16 {
            let mut improved = false;
            for cand in [
                (best_t - step).max(t_start),
                (best_t + step).min(t_end),
            ] {
                if let Some(q) = eval_at(degree, cps, weights, &knots, cand) {
                    let d = q - target;
                    let d2 = d.dot(d);
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best_t = cand;
                        improved = true;
                    }
                }
            }
            if !improved {
                step *= 0.5;
            }
        }
        best_t
    };
    let (mut ta, mut tb, rev_trim) = if let Some((p0, p1)) = trim
        && needs_trim
    {
        let t0 = project_t(p0);
        let t1 = project_t(p1);
        if t0 <= t1 {
            (t0, t1, false)
        } else {
            (t1, t0, true)
        }
    } else {
        (t_start, t_end, false)
    };
    if let Some((p0, p1)) = trim
        && needs_trim
        && (tb - ta).abs() <= 1e-12
    {
        return Some(vec![p0, p1]);
    }
    ta = ta.clamp(t_start, t_end);
    tb = tb.clamp(t_start, t_end);
    let mut spans = Vec::new();
    let mut prev = ta;
    for &k in knots_unique {
        if k > prev + 1e-12 && k <= tb + 1e-12 {
            let clamped = k.min(tb);
            spans.push((prev, clamped));
            prev = clamped;
        }
    }
    if prev < tb - 1e-12 || spans.is_empty() {
        spans.push((prev, tb));
    }
    let per_span = (MAX_BSPLINE_SAMPLES / spans.len()).clamp(4, 16);
    let mut out = Vec::with_capacity(spans.len().saturating_mul(per_span).saturating_add(1));
    for (si, &(a, b)) in spans.iter().enumerate() {
        let start_k = usize::from(si > 0);
        for k in start_k..=per_span {
            let f = f64::from(u32::try_from(k).unwrap_or(0))
                / f64::from(u32::try_from(per_span).unwrap_or(1));
            let t = a + (b - a) * f;
            if let Some(p) = eval_at(degree, cps, weights, &knots, t) {
                out.push(p);
            }
        }
    }
    if rev_trim {
        out.reverse();
    }
    if let Some((p0, p1)) = trim
        && out.len() >= 2
    {
        if let Some(first) = out.first_mut() {
            *first = p0;
        }
        if let Some(last) = out.last_mut() {
            *last = p1;
        }
    }
    (out.len() >= 2).then_some(out)
}

pub(crate) fn eval_bspline_curve(
    degree: usize,
    cps: &[V3],
    weights: Option<&[f64]>,
    mults: &[usize],
    knots_unique: &[f64],
) -> Option<Vec<V3>> {
    eval_bspline_curve_trimmed(degree, cps, weights, mults, knots_unique, None)
}

pub(crate) fn extract_sub_entity<'a>(args: &'a str, target: &str) -> Option<&'a str> {
    let mut pos = 0_usize;
    let bytes = args.as_bytes();
    while pos < bytes.len() {
        let rest = args.get(pos..)?;
        let hit = rest.find(target)?;
        let start = pos + hit;
        let prev_ok = start == 0
            || bytes
                .get(start - 1)
                .is_some_and(|&b| !b.is_ascii_alphanumeric() && b != b'_');
        let mut open = start + target.len();
        while bytes.get(open).is_some_and(|b| b.is_ascii_whitespace()) {
            open += 1;
        }
        if prev_ok && bytes.get(open) == Some(&b'(') {
            let mut depth = 0_usize;
            let mut in_str = false;
            let mut i = open;
            while let Some(&b) = bytes.get(i) {
                if b == b'\'' {
                    in_str = !in_str;
                } else if !in_str {
                    if b == b'(' {
                        depth += 1;
                    } else if b == b')' {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            return args.get(open + 1..i);
                        }
                    }
                }
                i += 1;
            }
            return None;
        }
        pos = start + target.len();
    }
    None
}

pub(crate) struct ParsedBspline {
    pub(crate) degree: usize,
    pub(crate) cp_refs: Vec<u64>,
    pub(crate) weights: Option<Vec<f64>>,
    pub(crate) mults: Vec<usize>,
    pub(crate) knots: Vec<f64>,
}

pub(crate) fn parse_bspline_with_knots(args: &str) -> Option<ParsedBspline> {
    let fields = split_top_level_csv(args).ok()?;
    let degree = fields.get(1)?.trim().parse::<usize>().ok()?;
    let cp_refs = parse_ref_list(fields.get(2)?).ok()?;
    let mults = parse_usize_list(fields.get(6)?).ok()?;
    let knots = parse_f64_list(fields.get(7)?, "step.read.bspline.knot")?;
    Some(ParsedBspline { degree, cp_refs, weights: None, mults, knots })
}

fn make_clamped_knots(n: usize, deg: usize) -> Option<(Vec<usize>, Vec<f64>)> {
    if n < deg + 1 {
        return None;
    }
    let spans = n - deg;
    if spans == 1 {
        return Some((vec![deg + 1, deg + 1], vec![0.0, 1.0]));
    }
    let mut mults = Vec::with_capacity(spans + 1);
    let mut knots = Vec::with_capacity(spans + 1);
    mults.push(deg + 1);
    knots.push(0.0);
    for k in 1..spans {
        mults.push(1);
        knots.push(f64::from(u32::try_from(k).unwrap_or(1)));
    }
    mults.push(deg + 1);
    knots.push(f64::from(u32::try_from(spans).unwrap_or(1)));
    Some((mults, knots))
}

pub(crate) fn parse_uniform_bspline_curve(name: &str, args: &str) -> Option<ParsedBspline> {
    let fields = split_top_level_csv(args).ok()?;
    let degree = fields.get(1)?.trim().parse::<usize>().ok()?;
    let cp_refs = parse_ref_list(fields.get(2)?).ok()?;
    let (mults, knots) = match name {
        "BEZIER_CURVE" => (vec![degree + 1, degree + 1], vec![0.0, 1.0]),
        _ => make_clamped_knots(cp_refs.len(), degree)?,
    };
    Some(ParsedBspline { degree, cp_refs, weights: None, mults, knots })
}

pub(crate) fn parse_complex_bspline(args: &str) -> Option<ParsedBspline> {
    let bc = extract_sub_entity(args, "B_SPLINE_CURVE")?;
    let bcf = split_top_level_csv(bc).ok()?;
    let degree = bcf.first()?.trim().parse::<usize>().ok()?;
    let cp_refs = parse_ref_list(bcf.get(1)?).ok()?;
    let (mults, knots) = if let Some(wk) = extract_sub_entity(args, "B_SPLINE_CURVE_WITH_KNOTS") {
        let wkf = split_top_level_csv(wk).ok()?;
        (
            parse_usize_list(wkf.first()?).ok()?,
            parse_f64_list(wkf.get(1)?, "step.read.rbspline.knot")?,
        )
    } else if extract_sub_entity(args, "BEZIER_CURVE").is_some() {
        (vec![degree + 1, degree + 1], vec![0.0, 1.0])
    } else if extract_sub_entity(args, "QUASI_UNIFORM_CURVE").is_some()
        || extract_sub_entity(args, "UNIFORM_CURVE").is_some()
    {
        make_clamped_knots(cp_refs.len(), degree)?
    } else {
        return None;
    };
    let weights = extract_sub_entity(args, "RATIONAL_B_SPLINE_CURVE")
        .and_then(|rc| parse_f64_list(rc.trim(), "step.read.rbspline.w"));
    Some(ParsedBspline { degree, cp_refs, weights, mults, knots })
}

pub(crate) fn sample_hyperbola(
    f: Frame3,
    semi_axis: f64,
    semi_imag: f64,
    p0: V3,
    p1: V3,
) -> Option<Vec<V3>> {
    if !semi_axis.is_finite() || !semi_imag.is_finite() || semi_axis <= 1e-12 || semi_imag <= 1e-12 {
        return None;
    }
    let up = f.ortho_up();
    let d0 = p0 - f.origin;
    let d1 = p1 - f.origin;
    let t0 = (d0.dot(up) / semi_imag).asinh();
    let t1 = (d1.dot(up) / semi_imag).asinh();
    let steps = 16_u32;
    let mut out = Vec::with_capacity(17);
    out.push(p0);
    for k in 1..steps {
        let s = f64::from(k) / f64::from(steps);
        let t = t0 + (t1 - t0) * s;
        out.push(f.origin + f.side * (semi_axis * t.cosh()) + up * (semi_imag * t.sinh()));
    }
    out.push(p1);
    Some(out)
}

pub(crate) fn sample_parabola(f: Frame3, focal: f64, p0: V3, p1: V3) -> Option<Vec<V3>> {
    if !focal.is_finite() || focal <= 1e-12 {
        return None;
    }
    let up = f.ortho_up();
    let d0 = p0 - f.origin;
    let d1 = p1 - f.origin;
    let t0 = d0.dot(up) / (2.0 * focal);
    let t1 = d1.dot(up) / (2.0 * focal);
    let steps = 16_u32;
    let mut out = Vec::with_capacity(17);
    out.push(p0);
    for k in 1..steps {
        let s = f64::from(k) / f64::from(steps);
        let t = t0 + (t1 - t0) * s;
        out.push(f.origin + f.side * (focal * t * t) + up * (2.0 * focal * t));
    }
    out.push(p1);
    Some(out)
}

pub(crate) fn sample_ellipse(
    f: Frame3,
    r1: f64,
    r2: f64,
    p0: V3,
    p1: V3,
    closed: bool,
    forward: bool,
) -> Option<Vec<V3>> {
    if !r1.is_finite() || !r2.is_finite() || r1 <= 1e-12 || r2 <= 1e-12 {
        return None;
    }
    let up = f.ortho_up();
    let point_at = |theta: f64| {
        let (st, ct) = theta.sin_cos();
        f.origin + f.side * (r1 * ct) + up * (r2 * st)
    };
    if closed {
        let step = TAU / f64::from(u32::try_from(CIRCLE_SEGMENTS).unwrap_or(32));
        let sign = if forward { 1.0 } else { -1.0 };
        let mut out = Vec::with_capacity(CIRCLE_SEGMENTS + 1);
        for k in 0..=CIRCLE_SEGMENTS {
            out.push(point_at(f64::from(u32::try_from(k).unwrap_or(0)) * step * sign));
        }
        return Some(out);
    }
    let d0 = p0 - f.origin;
    let d1 = p1 - f.origin;
    let a0 = (d0.dot(up) / r2).atan2(d0.dot(f.side) / r1);
    let a1 = (d1.dot(up) / r2).atan2(d1.dot(f.side) / r1);
    let mut da = a1 - a0;
    if forward {
        while da <= 1e-9 {
            da += TAU;
        }
    } else {
        while da >= -1e-9 {
            da -= TAU;
        }
    }
    let mut steps = 2_u32;
    while steps < 64 && da.abs() / f64::from(steps) > TAU / 32.0 {
        steps = steps.saturating_add(1);
    }
    let mut out = Vec::with_capacity(usize::try_from(steps).unwrap_or(2) + 1);
    out.push(p0);
    for k in 1..steps {
        let t = f64::from(k) / f64::from(steps);
        out.push(point_at(a0 + da * t));
    }
    out.push(p1);
    Some(out)
}

pub(crate) fn stitch_open_fragments(frags: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
    let mut closed = Vec::new();
    let mut open = Vec::new();
    for mut f in frags {
        if f.len() >= 2 && f.first() == f.last() {
            f.pop();
            if f.len() >= 3 {
                closed.push(f);
            }
        } else if f.len() >= 2 {
            open.push(f);
        }
    }
    let mut changed = true;
    while changed && open.len() >= 2 {
        changed = false;
        'outer: for i in 0..open.len() {
            for j in (i + 1)..open.len() {
                let (Some(a), Some(b)) = (open.get(i), open.get(j)) else {
                    continue;
                };
                let (a0, al, b0, bl) = (
                    a.first().copied(),
                    a.last().copied(),
                    b.first().copied(),
                    b.last().copied(),
                );
                let join = if al == b0 {
                    Some((false, false))
                } else if al == bl {
                    Some((false, true))
                } else if a0 == bl {
                    Some((true, false))
                } else if a0 == b0 {
                    Some((true, true))
                } else {
                    None
                };
                if let Some((rev_a, rev_b)) = join {
                    let mut kb = open.remove(j);
                    let mut ka = open.remove(i);
                    if rev_a { ka.reverse(); }
                    if rev_b { kb.reverse(); }
                    if ka.last() == kb.first() {
                        ka.extend(kb.into_iter().skip(1));
                    } else {
                        ka.extend(kb);
                    }
                    if ka.len() >= 2 && ka.first() == ka.last() {
                        ka.pop();
                        if ka.len() >= 3 {
                            closed.push(ka);
                        }
                    } else {
                        open.push(ka);
                    }
                    changed = true;
                    break 'outer;
                }
            }
        }
    }
    for mut f in open {
        if f.len() >= 2 && f.first() == f.last() {
            f.pop();
        }
        if f.len() >= 3 {
            closed.push(f);
        }
    }
    closed
}
