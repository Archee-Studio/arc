use core::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutDirection {
    UpMill,
    ClimbMill,
    Slot,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChatterInput {
    pub diameter_mm: f64,
    pub flutes: u16,
    pub stickout_mm: f64,
    pub ae_mm: f64,
    pub kt_n_mm2: f64,
    pub kr_ratio: f64,
    pub damping_ratio: f64,
    pub direction: CutDirection,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StabilityPoint {
    pub omega_c_rad_s: f64,
    pub rpm: f64,
    pub a_lim_mm: f64,
    pub lobe: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StabilityReport {
    pub natural_freq_hz: f64,
    pub stiffness_n_m: f64,
    pub min_a_lim_mm: f64,
    pub points: Vec<StabilityPoint>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChatterAction {
    Stable { rpm: f64, ap_mm: f64, a_lim_mm: f64 },
    ShiftedRpm { old_rpm: f64, new_rpm: f64, ap_mm: f64, a_lim_mm: f64 },
    ClampedAp { rpm: f64, old_ap_mm: f64, new_ap_mm: f64, a_lim_mm: f64 },
}

#[derive(Debug, Clone, Copy)]
struct C64 {
    re: f64,
    im: f64,
}

impl C64 {
    fn mul(self, o: Self) -> Self {
        Self { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }

    fn div(self, o: Self) -> Option<Self> {
        let den = o.re * o.re + o.im * o.im;
        if den <= 1e-30 || !den.is_finite() {
            return None;
        }
        Some(Self {
            re: (self.re * o.re + self.im * o.im) / den,
            im: (self.im * o.re - self.re * o.im) / den,
        })
    }

    fn sqrt(self) -> Self {
        let r = self.re.hypot(self.im);
        let re = (0.5 * (r + self.re)).max(0.0).sqrt();
        let im_mag = (0.5 * (r - self.re)).max(0.0).sqrt();
        Self { re, im: if self.im < 0.0 { -im_mag } else { im_mag } }
    }
}

#[must_use]
pub fn immersion_angles(ae_mm: f64, diameter_mm: f64, direction: CutDirection) -> (f64, f64) {
    let d = diameter_mm.max(1e-6);
    let ratio = (2.0 * ae_mm / d).clamp(0.0, 2.0);
    let arg = (1.0 - ratio).clamp(-1.0, 1.0);
    match direction {
        CutDirection::Slot => (0.0, PI),
        CutDirection::UpMill => (0.0, arg.acos()),
        CutDirection::ClimbMill => (arg.acos(), PI),
    }
}

#[must_use]
pub fn directional_factors(phi_st: f64, phi_ex: f64, kr: f64) -> [[f64; 2]; 2] {
    let eval = |p: f64| {
        let (s2, c2) = (2.0 * p).sin_cos();
        let xx = 0.5 * (c2 - 2.0 * kr * p + kr * s2);
        let xy = 0.5 * (-s2 - 2.0 * p + kr * c2);
        let yx = 0.5 * (-s2 + 2.0 * p + kr * c2);
        let yy = 0.5 * (-c2 - 2.0 * kr * p - kr * s2);
        (xx, xy, yx, yy)
    };
    let (ax, ay, az, aw) = eval(phi_ex);
    let (bx, by, bz, bw) = eval(phi_st);
    [[ax - bx, ay - by], [az - bz, aw - bw]]
}

#[must_use]
pub fn cantilever_modal_params(diameter_mm: f64, stickout_mm: f64) -> (f64, f64) {
    let d_m = (0.85 * diameter_mm.max(0.1)) * 1e-3;
    let l_m = stickout_mm.max(1.0) * 1e-3;
    let e_pa = 600e9;
    let rho = 14_500.0;
    let area = PI * d_m * d_m * 0.25;
    let inertia = PI * d_m.powi(4) / 64.0;
    let k = (3.0 * e_pa * inertia) / l_m.powi(3);
    let m_eff = (0.236 * rho * area * l_m).max(1e-9);
    let omega_n = (k / m_eff).sqrt();
    (k, omega_n)
}

#[must_use]
pub fn stability_lobes(input: ChatterInput) -> StabilityReport {
    let (k_n_m, omega_n) = cantilever_modal_params(input.diameter_mm, input.stickout_mm);
    let zeta = input.damping_ratio.clamp(0.005, 0.25);
    let kr = input.kr_ratio.clamp(0.05, 1.0);
    let flutes = f64::from(input.flutes.max(1));
    let kt_pa = input.kt_n_mm2.max(50.0) * 1e6;
    let (phi_st, phi_ex) = immersion_angles(input.ae_mm, input.diameter_mm, input.direction);
    let a0 = directional_factors(phi_st, phi_ex, kr);
    let a0_det = a0[0][0] * a0[1][1] - a0[0][1] * a0[1][0];
    let a0_tr = -(a0[0][0] + a0[1][1]);
    let mut min_a_lim = f64::INFINITY;
    let mut points = Vec::new();
    let steps = 120_u32;
    for i in 0..=steps {
        let frac = f64::from(i) / f64::from(steps);
        let r = 0.85 + 0.60 * frac;
        let omega_c = r * omega_n;
        let phi_den = C64 { re: 1.0 - r * r, im: 2.0 * zeta * r };
        let Some(phi) = (C64 { re: 1.0 / k_n_m, im: 0.0 }).div(phi_den) else {
            continue;
        };
        let a_quad = phi.mul(phi).mul(C64 { re: a0_det, im: 0.0 });
        let b_quad = phi.mul(C64 { re: a0_tr, im: 0.0 });
        let disc = b_quad.mul(b_quad);
        let disc = C64 { re: disc.re - 4.0 * a_quad.re, im: disc.im - 4.0 * a_quad.im };
        let root = disc.sqrt();
        let candidates = if a0_det.abs() > 1e-12 {
            let num1 = C64 { re: -b_quad.re + root.re, im: -b_quad.im + root.im };
            let num2 = C64 { re: -b_quad.re - root.re, im: -b_quad.im - root.im };
            let den = C64 { re: 2.0 * a_quad.re, im: 2.0 * a_quad.im };
            [num1.div(den), num2.div(den)]
        } else if a0_tr.abs() > 1e-12 {
            let lin = (C64 { re: -1.0 / a0_tr, im: 0.0 }).div(phi);
            [lin, None]
        } else {
            [None, None]
        };
        for lam in candidates.into_iter().flatten() {
            if lam.re >= -1e-9 || !lam.re.is_finite() || !lam.im.is_finite() {
                continue;
            }
            let kappa = lam.im / lam.re;
            let a_lim_m = -(2.0 * PI * lam.re * (1.0 + kappa * kappa)) / (flutes * kt_pa);
            let a_lim_mm = a_lim_m * 1000.0;
            if !a_lim_mm.is_finite() || a_lim_mm <= 0.0 {
                continue;
            }
            min_a_lim = min_a_lim.min(a_lim_mm);
            let eps = PI - 2.0 * kappa.atan();
            for lobe in 0..=12_u32 {
                let den = flutes * (2.0 * PI * f64::from(lobe) + eps);
                if den <= 1e-9 {
                    continue;
                }
                let rpm = (60.0 * omega_c) / den;
                if rpm.is_finite() && (100.0..=60_000.0).contains(&rpm) {
                    points.push(StabilityPoint { omega_c_rad_s: omega_c, rpm, a_lim_mm, lobe });
                }
            }
        }
    }
    points.sort_by(|a, b| a.rpm.total_cmp(&b.rpm));
    let safe_min = if min_a_lim.is_finite() { min_a_lim } else { 0.2 };
    StabilityReport {
        natural_freq_hz: omega_n / (2.0 * PI),
        stiffness_n_m: k_n_m,
        min_a_lim_mm: safe_min,
        points,
    }
}

#[must_use]
pub fn a_lim_at_rpm(report: &StabilityReport, rpm: f64) -> f64 {
    let mut best = f64::INFINITY;
    let window = (rpm * 0.05).max(150.0);
    for pt in &report.points {
        if (pt.rpm - rpm).abs() <= window {
            best = best.min(pt.a_lim_mm);
        }
    }
    if best.is_finite() { best } else { report.min_a_lim_mm }
}

#[must_use]
pub fn stabilize_cut(
    input: ChatterInput,
    rpm: f64,
    max_rpm: f64,
    ap_mm: f64,
) -> (StabilityReport, ChatterAction) {
    let report = stability_lobes(input);
    let current_lim = a_lim_at_rpm(&report, rpm);
    if ap_mm <= 0.85 * current_lim {
        return (report, ChatterAction::Stable { rpm, ap_mm, a_lim_mm: current_lim });
    }
    let lo = 0.65 * rpm;
    let hi = (1.25 * rpm).min(max_rpm.max(rpm));
    let mut best_rpm: Option<(f64, f64)> = None;
    let steps = 40_u32;
    for i in 0..=steps {
        let cand = lo + (hi - lo) * (f64::from(i) / f64::from(steps));
        if cand <= 100.0 {
            continue;
        }
        let lim = a_lim_at_rpm(&report, cand);
        if ap_mm <= 0.85 * lim {
            let dist = (cand - rpm).abs();
            if best_rpm.is_none_or(|(prev, _)| dist < (prev - rpm).abs()) {
                best_rpm = Some((cand, lim));
            }
        }
    }
    if let Some((new_rpm, lim)) = best_rpm {
        return (report, ChatterAction::ShiftedRpm { old_rpm: rpm, new_rpm, ap_mm, a_lim_mm: lim });
    }
    let new_ap = (0.80 * current_lim).max(0.05);
    (report, ChatterAction::ClampedAp { rpm, old_ap_mm: ap_mm, new_ap_mm: new_ap, a_lim_mm: current_lim })
}

impl ChatterAction {
    #[must_use]
    pub fn gcode_note(&self) -> Option<String> {
        match *self {
            Self::Stable { .. } => None,
            Self::ShiftedRpm { old_rpm, new_rpm, a_lim_mm, .. } => Some(format!(
                "CHATTER: RPM {old_rpm:.0}->{new_rpm:.0} ALIM={a_lim_mm:.2}MM"
            )),
            Self::ClampedAp { rpm, old_ap_mm, new_ap_mm, a_lim_mm } => Some(format!(
                "CHATTER: AP {old_ap_mm:.2}->{new_ap_mm:.2}MM AT S{rpm:.0} ALIM={a_lim_mm:.2}MM"
            )),
        }
    }
}
