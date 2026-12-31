use std::f64::consts::PI;

use crate::algebraic::{Constraint, Variable};

#[derive(Debug, Clone, PartialEq)]
pub struct BeltGeometry {
    pub center_distance_mm: f64,
    pub datum_length_mm: f64,
    pub wrap_small_rad: f64,
    pub wrap_large_rad: f64,
    pub wrap_small_deg: f64,
    pub wrap_ok: bool,
    pub speed_ratio: f64,
    pub tension_ratio: f64,
}

fn at(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(0.0)
}

#[must_use]
pub fn belt_geometry(
    driver_d_mm: f64,
    driven_d_mm: f64,
    dx_mm: f64,
    dz_mm: f64,
    groove_angle_deg: f64,
    friction_mu: f64,
    slip: f64,
) -> Option<BeltGeometry> {
    let c = dx_mm.hypot(dz_mm);
    if !c.is_finite() || c <= 1e-9 || driver_d_mm <= 0.0 || driven_d_mm <= 0.0 {
        return None;
    }
    let (d_small, d_large) = (driver_d_mm.min(driven_d_mm), driver_d_mm.max(driven_d_mm));
    let diff = d_large - d_small;
    if diff >= 2.0 * c {
        return None;
    }
    let datum_length_mm = 2.0 * c + 0.5 * PI * (d_large + d_small) + (diff * diff) / (4.0 * c);
    let wrap_small_rad = PI - 2.0 * (diff / (2.0 * c)).clamp(-1.0, 1.0).asin();
    let wrap_large_rad = 2.0 * PI - wrap_small_rad;
    let wrap_small_deg = wrap_small_rad.to_degrees();
    let half_wedge = (groove_angle_deg.clamp(20.0, 180.0) * 0.5).to_radians();
    let mu_eff = friction_mu.max(0.0) / half_wedge.sin().max(1e-6);
    let tension_ratio = (mu_eff * wrap_small_rad).exp();
    let speed_ratio = (driver_d_mm / driven_d_mm) * (1.0 - slip.clamp(0.0, 0.25));
    Some(BeltGeometry {
        center_distance_mm: c,
        datum_length_mm,
        wrap_small_rad,
        wrap_large_rad,
        wrap_small_deg,
        wrap_ok: wrap_small_deg >= 120.0,
        speed_ratio,
        tension_ratio,
    })
}

#[must_use]
pub fn center_distance_for_length(datum_len_mm: f64, d_small_mm: f64, d_large_mm: f64) -> Option<f64> {
    if !datum_len_mm.is_finite() || d_small_mm <= 0.0 || d_large_mm < d_small_mm {
        return None;
    }
    let b = datum_len_mm - 0.5 * PI * (d_large_mm + d_small_mm);
    let diff = d_large_mm - d_small_mm;
    let disc = b * b - 2.0 * diff * diff;
    if !disc.is_finite() || disc < 0.0 {
        return None;
    }
    let c = (b + disc.sqrt()) * 0.25;
    (c.is_finite() && c > 0.0).then_some(c)
}

#[must_use]
pub fn grashof_crank_rocker(ground: f64, crank: f64, coupler: f64, rocker: f64) -> bool {
    let mut ls = [ground, crank, coupler, rocker];
    ls.sort_by(f64::total_cmp);
    let (Some(&s), Some(&p), Some(&q), Some(&l)) = (ls.first(), ls.get(1), ls.get(2), ls.get(3)) else {
        return false;
    };
    s > 0.0 && s + l <= p + q && (crank - s).abs() <= 1e-9
}

pub fn crank_slider_exact(r: f64, rod: f64, offset: f64, theta: f64) -> Option<(f64, f64)> {
    let (st, ct) = theta.sin_cos();
    let ratio = (offset - r * st) / rod;
    if !ratio.is_finite() || ratio.abs() > 1.0 {
        return None;
    }
    let beta = ratio.asin();
    let s = r * ct + rod * beta.cos();
    Some((beta, s))
}

pub fn crank_slider_system(
    r: f64,
    rod: f64,
    offset: f64,
    theta: f64,
    guess: Option<&[f64]>,
) -> Option<(Vec<Variable>, Vec<Constraint>)> {
    let inv_l = 1.0 / rod.max(1e-9);
    let (st, ct) = theta.sin_cos();
    let (b0, s0) = match guess {
        Some(g) if g.len() >= 2 => (at(g, 0), at(g, 1)),
        _ => crank_slider_exact(r, rod, offset, theta)?,
    };
    let vars = vec![
        Variable::new("beta", b0, -PI * 0.49, PI * 0.49),
        Variable::unbounded("s", s0),
    ];
    let c_x = Constraint::new("loop_x", move |x| {
        let (b, s) = (at(x, 0), at(x, 1));
        (r * ct + rod * b.cos() - s) * inv_l
    })
    .with_gradient(move |x| vec![-x.first().copied().unwrap_or(0.0).sin(), -inv_l]);
    let c_y = Constraint::new("loop_y", move |x| {
        let b = at(x, 0);
        (r * st + rod * b.sin() - offset) * inv_l
    })
    .with_gradient(move |x| vec![x.first().copied().unwrap_or(0.0).cos(), 0.0]);
    Some((vars, vec![c_x, c_y]))
}

pub fn four_bar_exact(
    l1: f64,
    l2: f64,
    l3: f64,
    l4: f64,
    theta2: f64,
    elbow_up: bool,
) -> Option<(f64, f64, f64)> {
    let (s2, c2) = theta2.sin_cos();
    let bx = l2 * c2;
    let by = l2 * s2;
    let dx = l1 - bx;
    let dy = -by;
    let d = dx.hypot(dy);
    if !d.is_finite() || d <= 1e-9 || d > l3 + l4 || d < (l3 - l4).abs() {
        return None;
    }
    let cos_mu = ((l3 * l3 + l4 * l4 - d * d) / (2.0 * l3 * l4)).clamp(-1.0, 1.0);
    let mu = cos_mu.acos();
    let a = (l3 * l3 - l4 * l4 + d * d) / (2.0 * d);
    let h = (l3 * l3 - a * a).max(0.0).sqrt();
    let base_ang = dy.atan2(dx);
    let sign = if elbow_up { 1.0 } else { -1.0 };
    let cx = bx + (a * dx - sign * h * dy) / d;
    let cy = by + (a * dy + sign * h * dx) / d;
    let _ = base_ang;
    let theta3 = (cy - by).atan2(cx - bx);
    let theta4 = cy.atan2(cx - l1);
    Some((theta3, theta4, mu))
}

pub fn four_bar_system(
    l1: f64,
    l2: f64,
    l3: f64,
    l4: f64,
    theta2: f64,
    elbow_up: bool,
    guess: Option<&[f64]>,
) -> Option<(Vec<Variable>, Vec<Constraint>)> {
    let l_ref = l1.max(l3).max(l4).max(1.0);
    let inv = 1.0 / l_ref;
    let (s2, c2) = theta2.sin_cos();
    let (t3_0, t4_0) = match guess {
        Some(g) if g.len() >= 2 => (at(g, 0), at(g, 1)),
        _ => {
            let (a, b, _) = four_bar_exact(l1, l2, l3, l4, theta2, elbow_up)?;
            (a, b)
        }
    };
    let vars = vec![Variable::unbounded("theta3", t3_0), Variable::unbounded("theta4", t4_0)];
    let c_x = Constraint::new("loop4_x", move |x| {
        let (t3, t4) = (at(x, 0), at(x, 1));
        (l2 * c2 + l3 * t3.cos() - l1 - l4 * t4.cos()) * inv
    })
    .with_gradient(move |x| {
        let (t3, t4) = (at(x, 0), at(x, 1));
        vec![-l3 * t3.sin() * inv, l4 * t4.sin() * inv]
    });
    let c_y = Constraint::new("loop4_y", move |x| {
        let (t3, t4) = (at(x, 0), at(x, 1));
        (l2 * s2 + l3 * t3.sin() - l4 * t4.sin()) * inv
    })
    .with_gradient(move |x| {
        let (t3, t4) = (at(x, 0), at(x, 1));
        vec![l3 * t3.cos() * inv, -l4 * t4.cos() * inv]
    });
    Some((vars, vec![c_x, c_y]))
}

pub fn radial_hub_system(
    crank_r: f64,
    hub_r: f64,
    rod_l: f64,
    angles: &[f64],
    master_keyed: bool,
    theta: f64,
    guess: Option<&[f64]>,
) -> Option<(Vec<Variable>, Vec<Constraint>)> {
    if angles.is_empty() || rod_l <= 0.0 || crank_r < 0.0 || hub_r < 0.0 {
        return None;
    }
    let inv = 1.0 / rod_l;
    let (st, ct) = theta.sin_cos();
    let cx = crank_r * ct;
    let cy = crank_r * st;
    let n = angles.len();
    let mut vars = Vec::with_capacity(1 + 2 * n);
    let hub0 = guess.and_then(|g| g.first().copied()).unwrap_or(0.0);
    vars.push(Variable::unbounded("hub_angle", hub0));
    for (k, &ak) in angles.iter().enumerate() {
        let (sa, ca) = ak.sin_cos();
        let kx = cx + hub_r * (hub0 + ak).cos();
        let ky = cy + hub_r * (hub0 + ak).sin();
        let perp = ky * ca - kx * sa;
        let bk = ak + (perp / rod_l).clamp(-0.99, 0.99).asin();
        let sk = kx * ca + ky * sa + rod_l * (bk - ak).cos();
        let b_init = guess.and_then(|g| g.get(1 + 2 * k).copied()).unwrap_or(bk);
        let s_init = guess.and_then(|g| g.get(2 + 2 * k).copied()).unwrap_or(sk);
        vars.push(Variable::unbounded(format!("beta_{k}"), b_init));
        vars.push(Variable::unbounded(format!("s_{k}"), s_init));
    }
    let nvars = vars.len();
    let mut cs = Vec::with_capacity(2 * n + usize::from(master_keyed));
    for (k, &ak) in angles.iter().enumerate() {
        let (sa, ca) = ak.sin_cos();
        let bi = 1 + 2 * k;
        let si = 2 + 2 * k;
        cs.push(
            Constraint::new(format!("rad_ax_{k}"), move |x| {
                let (h, b, s) = (at(x, 0), at(x, bi), at(x, si));
                let (sh, ch) = (h + ak).sin_cos();
                let kx = cx + hub_r * ch;
                let ky = cy + hub_r * sh;
                (kx * ca + ky * sa + rod_l * (b - ak).cos() - s) * inv
            })
            .with_gradient(move |x| {
                let mut g = vec![0.0; nvars];
                let (h, b) = (at(x, 0), at(x, bi));
                let (sh, ch) = (h + ak).sin_cos();
                if let Some(slot) = g.first_mut() {
                    *slot = hub_r * (-sh * ca + ch * sa) * inv;
                }
                if let Some(slot) = g.get_mut(bi) {
                    *slot = -(b - ak).sin();
                }
                if let Some(slot) = g.get_mut(si) {
                    *slot = -inv;
                }
                g
            }),
        );
        cs.push(
            Constraint::new(format!("rad_perp_{k}"), move |x| {
                let (h, b) = (at(x, 0), at(x, bi));
                let (sh, ch) = (h + ak).sin_cos();
                let kx = cx + hub_r * ch;
                let ky = cy + hub_r * sh;
                (ky * ca - kx * sa + rod_l * (b - ak).sin()) * inv
            })
            .with_gradient(move |x| {
                let mut g = vec![0.0; nvars];
                let (h, b) = (at(x, 0), at(x, bi));
                let (sh, ch) = (h + ak).sin_cos();
                if let Some(slot) = g.first_mut() {
                    *slot = hub_r * (ch * ca + sh * sa) * inv;
                }
                if let Some(slot) = g.get_mut(bi) {
                    *slot = (b - ak).cos();
                }
                g
            }),
        );
    }
    if master_keyed {
        let a0 = angles.first().copied().unwrap_or(0.0);
        cs.push(
            Constraint::new("master_key", move |x| at(x, 0) - (at(x, 1) - a0)).with_gradient(move |_| {
                let mut g = vec![0.0; nvars];
                if let Some(s) = g.first_mut() { *s = 1.0; }
                if let Some(s) = g.get_mut(1) { *s = -1.0; }
                g
            }),
        );
    }
    Some((vars, cs))
}

pub fn stephenson_valve_x(
    ecc_r: f64,
    advance_rad: f64,
    ecc_rod: f64,
    link_chord: f64,
    link_arc_r: f64,
    notch: f64,
    theta: f64,
) -> Option<(f64, f64)> {
    if ecc_rod <= 0.0 || link_chord <= 0.0 || link_arc_r <= 0.0 {
        return None;
    }
    let u = notch.clamp(-1.0, 1.0);
    let (sf, cf) = (theta + advance_rad).sin_cos();
    let (sb, cb) = (theta - advance_rad).sin_cos();
    let (efx, efy) = (ecc_r * cf, ecc_r * sf);
    let (ebx, eby) = (ecc_r * cb, ecc_r * sb);
    let c = 0.5 * link_chord;
    let pf_x = efx + (ecc_rod * ecc_rod - (c - efy).powi(2)).max(0.0).sqrt();
    let pb_x = ebx + (ecc_rod * ecc_rod - (-c - eby).powi(2)).max(0.0).sqrt();
    let link_x = 0.5 * (1.0 + u) * pf_x + 0.5 * (1.0 - u) * pb_x;
    let arc_sag = link_arc_r - (link_arc_r * link_arc_r - (u * c).powi(2)).max(0.0).sqrt();
    let slip_mm = (u * c) - 0.5 * (efy + eby);
    Some((link_x - arc_sag, slip_mm))
}
