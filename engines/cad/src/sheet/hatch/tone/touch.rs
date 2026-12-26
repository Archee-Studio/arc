use super::{overlaps, seg_dist_sq};
use crate::flat::{Box2, P2};

const MAX_CELLS: usize = 4096;
const MAX_DIM: usize = 128;
const MAX_SPAN_CELLS: usize = 16;
const DIRECT_LIMIT: usize = 256;

#[derive(Clone, Copy)]
struct Seg {
    a: P2,
    b: P2,
    box2: Box2,
}

#[derive(Clone, Copy)]
struct TouchTol {
    eps: f64,
    eps_sq: f64,
    pad: f64,
}

impl Seg {
    fn hits(self, other: Self, eps: f64, eps_sq: f64) -> bool {
        overlaps(self.box2, other.box2, eps)
            && seg_dist_sq(self.a, self.b, other.a, other.b) <= eps_sq
    }
}

struct Grid {
    gx: usize,
    gy: usize,
    ox: f64,
    oy: f64,
    inv_dx: f64,
    inv_dy: f64,
    counts: Vec<u32>,
    entries: Vec<u32>,
    big: Vec<u32>,
}

fn collect_edges(poly: &[P2], other: Box2, eps: f64) -> Option<(Vec<Seg>, Box2)> {
    let n = poly.len();
    let mut out = Vec::new();
    let (mut lx, mut ly) = (f64::INFINITY, f64::INFINITY);
    let (mut hx, mut hy) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for i in 0..n {
        let next = if i + 1 < n { i + 1 } else { 0 };
        let (Some(&a), Some(&b)) = (poly.get(i), poly.get(next)) else {
            continue;
        };
        let box2 = Box2::spanned(a, b);
        if overlaps(box2, other, eps) {
            lx = lx.min(box2.low.x);
            ly = ly.min(box2.low.y);
            hx = hx.max(box2.high.x);
            hy = hy.max(box2.high.y);
            out.push(Seg { a, b, box2 });
        }
    }
    if out.is_empty() {
        return None;
    }
    Some((
        out,
        Box2 {
            low: P2::new(lx, ly),
            high: P2::new(hx, hy),
        },
    ))
}

fn direct_touches(ea: &[Seg], eb: &[Seg], eps: f64, eps_sq: f64) -> bool {
    ea.iter()
        .any(|&sa| eb.iter().any(|&sb| sa.hits(sb, eps, eps_sq)))
}

fn cell_idx(v: f64, origin: f64, inv: f64, dim: usize) -> usize {
    let t = (v - origin) * inv;
    if !t.is_finite() || t < 1.0 {
        return 0;
    }
    let max_idx = dim.saturating_sub(1);
    let max_f = f64::from(u32::try_from(max_idx).unwrap_or(0));
    if t >= max_f {
        return max_idx;
    }
    let bits = t.to_bits();
    let exp_raw = (bits >> 52) & 0x7ff;
    let exp = exp_raw.saturating_sub(1023);
    if exp >= 52 {
        return max_idx;
    }
    let mant = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
    let val = mant >> (52 - exp);
    usize::try_from(val).unwrap_or(max_idx).min(max_idx)
}

fn dim_for(span: f64, avg: f64, eps: f64) -> usize {
    let max_dim_f = f64::from(u32::try_from(MAX_DIM).unwrap_or(128));
    let cell = (avg * 2.0).max(eps * 2.0).max(span / max_dim_f);
    if !cell.is_finite() || cell <= 0.0 {
        return 1;
    }
    cell_idx(span / cell + 1.0, 0.0, 1.0, MAX_DIM).max(1)
}

fn grid_dims(eb: &[Seg], w: f64, h: f64, eps: f64) -> Option<(usize, usize)> {
    let nb = eb.len();
    let nb_f = f64::from(u32::try_from(nb).ok()?).max(1.0);
    let (sum_w, sum_h) = eb.iter().fold((0.0, 0.0), |(sw, sh), s| {
        (
            sw + (s.box2.high.x - s.box2.low.x),
            sh + (s.box2.high.y - s.box2.low.y),
        )
    });
    let mut gx = dim_for(w, sum_w / nb_f, eps);
    let mut gy = dim_for(h, sum_h / nb_f, eps);
    let max_c = nb.saturating_mul(4).clamp(16, MAX_CELLS);
    while gx.saturating_mul(gy) > max_c {
        if gx >= gy && gx > 1 {
            gx = gx.div_ceil(2);
        } else if gy > 1 {
            gy = gy.div_ceil(2);
        } else {
            break;
        }
    }
    (gx.saturating_mul(gy) > 16).then_some((gx, gy))
}

fn build_grid(eb: &[Seg], inter: Box2, eps: f64) -> Option<Grid> {
    let w = inter.high.x - inter.low.x;
    let h = inter.high.y - inter.low.y;
    if !w.is_finite() || !h.is_finite() || w <= 1e-9 || h <= 1e-9 {
        return None;
    }
    let (gx, gy) = grid_dims(eb, w, h, eps)?;
    let ncells = gx.saturating_mul(gy);
    let inv_dx = f64::from(u32::try_from(gx).ok()?) / w;
    let inv_dy = f64::from(u32::try_from(gy).ok()?) / h;
    let (ox, oy) = (inter.low.x, inter.low.y);
    let mut counts = vec![0_u32; ncells + 1];
    let mut big = Vec::new();
    let mut bounds = Vec::with_capacity(eb.len());
    let mut total_refs = 0_usize;
    for (i, s) in eb.iter().enumerate() {
        let cx0 = cell_idx(s.box2.low.x, ox, inv_dx, gx);
        let cx1 = cell_idx(s.box2.high.x, ox, inv_dx, gx);
        let cy0 = cell_idx(s.box2.low.y, oy, inv_dy, gy);
        let cy1 = cell_idx(s.box2.high.y, oy, inv_dy, gy);
        let span = (cx1 - cx0 + 1).saturating_mul(cy1 - cy0 + 1);
        if span > MAX_SPAN_CELLS {
            big.push(u32::try_from(i).ok()?);
            bounds.push((u8::MAX, 0, 0, 0));
        } else {
            bounds.push((
                u8::try_from(cx0).ok()?,
                u8::try_from(cx1).ok()?,
                u8::try_from(cy0).ok()?,
                u8::try_from(cy1).ok()?,
            ));
            total_refs = total_refs.saturating_add(span);
            for r in cy0..=cy1 {
                let row = r * gx;
                for c in cx0..=cx1 {
                    if let Some(slot) = counts.get_mut(row + c + 1) {
                        *slot = slot.saturating_add(1);
                    }
                }
            }
        }
    }
    let mut acc = 0_u32;
    for slot in &mut counts {
        acc = acc.saturating_add(*slot);
        *slot = acc;
    }
    let entries = fill_entries(&bounds, &counts, gx, ncells, total_refs)?;
    Some(Grid {
        gx,
        gy,
        ox,
        oy,
        inv_dx,
        inv_dy,
        counts,
        entries,
        big,
    })
}

fn fill_entries(
    bounds: &[(u8, u8, u8, u8)],
    counts: &[u32],
    gx: usize,
    ncells: usize,
    total_refs: usize,
) -> Option<Vec<u32>> {
    let mut write_pos = counts.get(..ncells)?.to_vec();
    let mut entries = vec![0_u32; total_refs];
    for (i, &(x0, x1, y0, y1)) in bounds.iter().enumerate() {
        if x0 == u8::MAX {
            continue;
        }
        let bi = u32::try_from(i).ok()?;
        let (cx0, cx1) = (usize::from(x0), usize::from(x1));
        let (cy0, cy1) = (usize::from(y0), usize::from(y1));
        for r in cy0..=cy1 {
            let row = r * gx;
            for c in cx0..=cx1 {
                if let Some(pos) = write_pos.get_mut(row + c) {
                    if let Some(dst) = entries.get_mut(usize::try_from(*pos).ok()?) {
                        *dst = bi;
                    }
                    *pos = pos.saturating_add(1);
                }
            }
        }
    }
    Some(entries)
}

fn prune_active(active: &mut Vec<usize>, segs: &[Seg], query: Seg, eps: f64, eps_sq: f64) -> bool {
    let cut_x = query.box2.low.x;
    let mut k = 0_usize;
    while let Some(&idx) = active.get(k) {
        let Some(&other) = segs.get(idx) else {
            active.swap_remove(k);
            continue;
        };
        if other.box2.high.x + eps < cut_x {
            active.swap_remove(k);
        } else {
            if query.hits(other, eps, eps_sq) {
                return true;
            }
            k += 1;
        }
    }
    false
}

fn sweep_touches(mut ea: Vec<Seg>, mut eb: Vec<Seg>, eps: f64, eps_sq: f64) -> bool {
    ea.sort_unstable_by(|x, y| x.box2.low.x.total_cmp(&y.box2.low.x));
    eb.sort_unstable_by(|x, y| x.box2.low.x.total_cmp(&y.box2.low.x));
    let mut act_a = Vec::with_capacity(64);
    let mut act_b = Vec::with_capacity(64);
    let (mut ia, mut ib) = (0_usize, 0_usize);
    while let (Some(&sa), Some(&sb)) = (ea.get(ia), eb.get(ib)) {
        if sa.box2.low.x <= sb.box2.low.x {
            if prune_active(&mut act_b, &eb, sa, eps, eps_sq) {
                return true;
            }
            act_a.push(ia);
            ia += 1;
        } else {
            if prune_active(&mut act_a, &ea, sb, eps, eps_sq) {
                return true;
            }
            act_b.push(ib);
            ib += 1;
        }
    }
    while let Some(&sa) = ea.get(ia) {
        if prune_active(&mut act_b, &eb, sa, eps, eps_sq) {
            return true;
        }
        ia += 1;
    }
    while let Some(&sb) = eb.get(ib) {
        if prune_active(&mut act_a, &ea, sb, eps, eps_sq) {
            return true;
        }
        ib += 1;
    }
    false
}

fn query_cells(
    grid: &Grid,
    sa: Seg,
    eb: &[Seg],
    stamp: &mut [u32],
    epoch: u32,
    tol: TouchTol,
) -> bool {
    let cx0 = cell_idx(sa.box2.low.x - tol.pad, grid.ox, grid.inv_dx, grid.gx);
    let cx1 = cell_idx(sa.box2.high.x + tol.pad, grid.ox, grid.inv_dx, grid.gx);
    let cy0 = cell_idx(sa.box2.low.y - tol.pad, grid.oy, grid.inv_dy, grid.gy);
    let cy1 = cell_idx(sa.box2.high.y + tol.pad, grid.oy, grid.inv_dy, grid.gy);
    for r in cy0..=cy1 {
        let row = r * grid.gx;
        for c in cx0..=cx1 {
            let ci = row + c;
            let (Some(&start), Some(&end)) = (grid.counts.get(ci), grid.counts.get(ci + 1)) else {
                continue;
            };
            let (Ok(s_idx), Ok(e_idx)) = (usize::try_from(start), usize::try_from(end)) else {
                continue;
            };
            for &bi in grid.entries.get(s_idx..e_idx).into_iter().flatten() {
                let Ok(bidx) = usize::try_from(bi) else {
                    continue;
                };
                if let Some(mark) = stamp.get_mut(bidx) {
                    if *mark == epoch {
                        continue;
                    }
                    *mark = epoch;
                }
                if eb
                    .get(bidx)
                    .is_some_and(|&sb| sa.hits(sb, tol.eps, tol.eps_sq))
                {
                    return true;
                }
            }
        }
    }
    false
}

fn grid_touches(ea: Vec<Seg>, eb: Vec<Seg>, inter: Box2, eps: f64, eps_sq: f64) -> bool {
    let Some(grid) = build_grid(&eb, inter, eps) else {
        return sweep_touches(ea, eb, eps, eps_sq);
    };
    if grid.entries.is_empty() && grid.big.is_empty() {
        return false;
    }
    let max_abs = inter
        .low
        .x
        .abs()
        .max(inter.high.x.abs())
        .max(inter.low.y.abs())
        .max(inter.high.y.abs())
        .max(eps.abs())
        .max(1.0);
    let tol = TouchTol {
        eps,
        eps_sq,
        pad: 64.0_f64.mul_add(f64::EPSILON * max_abs, eps),
    };
    let mut stamp = vec![0_u32; eb.len()];
    let mut epoch = 0_u32;
    for &sa in &ea {
        let big_hit = grid.big.iter().any(|&bi| {
            usize::try_from(bi)
                .ok()
                .and_then(|idx| eb.get(idx))
                .is_some_and(|&sb| sa.hits(sb, tol.eps, tol.eps_sq))
        });
        if big_hit {
            return true;
        }
        if epoch == u32::MAX {
            stamp.fill(0);
            epoch = 1;
        } else {
            epoch += 1;
        }
        if query_cells(&grid, sa, &eb, &mut stamp, epoch, tol) {
            return true;
        }
    }
    false
}

pub(super) fn poly_touches_boxed(a: &[P2], ba: Box2, b: &[P2], bb: Box2, eps: f64) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let Some((ea, ta)) = collect_edges(a, bb, eps) else {
        return false;
    };
    let Some((eb, tb)) = collect_edges(b, ba, eps) else {
        return false;
    };
    let eps_sq = eps * eps;
    if !eps.is_finite() || eps < 0.0 || ea.len().saturating_mul(eb.len()) <= DIRECT_LIMIT {
        return direct_touches(&ea, &eb, eps, eps_sq);
    }
    let inter = Box2 {
        low: P2::new(ta.low.x.max(tb.low.x), ta.low.y.max(tb.low.y)),
        high: P2::new(ta.high.x.min(tb.high.x), ta.high.y.min(tb.high.y)),
    };
    if ea.len() >= eb.len() {
        grid_touches(ea, eb, inter, eps, eps_sq)
    } else {
        grid_touches(eb, ea, inter, eps, eps_sq)
    }
}
