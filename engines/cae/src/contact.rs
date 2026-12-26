use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, FRAC_PI_4, PI};

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ContactError {
    #[error("invalid material: {0}")]
    InvalidMaterial(&'static str),
    #[error("invalid geometry: {0}")]
    InvalidGeometry(&'static str),
    #[error("invalid parameter: {0}")]
    InvalidParameter(&'static str),
    #[error("empty contact patch")]
    EmptyPatch,
    #[error("mismatched buffer lengths")]
    LengthMismatch,
    #[error("non-finite result")]
    NonFiniteResult,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YieldStatus {
    Elastic,
    Yielded,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactState {
    Open,
    Stick,
    Slip,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FatigueStatus {
    Pass,
    Fail,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeldType {
    ButtFullPen,
    FilletTransverse,
    FilletLongitudinal,
    CruciformNonLoad,
    CruciformLoad,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FatClass {
    Fat100,
    Fat80,
    Fat71,
    Fat63,
    Fat50,
    Fat45,
    Fat36,
}

impl FatClass {
    #[must_use]
    pub const fn value_mpa(self) -> f64 {
        match self {
            Self::Fat100 => 100.0,
            Self::Fat80 => 80.0,
            Self::Fat71 => 71.0,
            Self::Fat63 => 63.0,
            Self::Fat50 => 50.0,
            Self::Fat45 => 45.0,
            Self::Fat36 => 36.0,
        }
    }
}
impl WeldType {
    #[must_use]
    pub const fn default_fat_class(self) -> FatClass {
        match self {
            Self::ButtFullPen => FatClass::Fat100,
            Self::FilletTransverse => FatClass::Fat80,
            Self::FilletLongitudinal => FatClass::Fat63,
            Self::CruciformNonLoad => FatClass::Fat71,
            Self::CruciformLoad => FatClass::Fat45,
        }
    }
    #[must_use]
    pub const fn default_thickness_exponent(self) -> f64 {
        match self {
            Self::ButtFullPen => 0.2,
            Self::FilletLongitudinal => 0.1,
            _ => 0.3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElasticPair {
    pub e1_pa: f64,
    pub nu1: f64,
    pub e2_pa: f64,
    pub nu2: f64,
    pub yield_pa: f64,
}
impl ElasticPair {
    pub fn effective_modulus(self) -> Result<f64, ContactError> {
        let ok = self.e1_pa.is_finite()
            && self.e1_pa > 0.0
            && self.e2_pa.is_finite()
            && self.e2_pa > 0.0
            && self.nu1.is_finite()
            && self.nu1 > -1.0
            && self.nu1 < 0.5
            && self.nu2.is_finite()
            && self.nu2 > -1.0
            && self.nu2 < 0.5
            && self.yield_pa.is_finite()
            && self.yield_pa > 0.0;
        if !ok {
            return Err(ContactError::InvalidMaterial("elastic pair"));
        }
        let e = 1.0
            / ((1.0 - self.nu1 * self.nu1) / self.e1_pa + (1.0 - self.nu2 * self.nu2) / self.e2_pa);
        if !e.is_finite() || e <= 0.0 {
            return Err(ContactError::NonFiniteResult);
        }
        Ok(e)
    }
}
fn eff_r(r1: f64, r2: f64) -> Result<f64, ContactError> {
    if r1.is_nan() || r2.is_nan() || r1.abs() <= 1.0e-30 || r2.abs() <= 1.0e-30 {
        return Err(ContactError::InvalidGeometry("radius"));
    }
    let ir = 1.0 / r1 + 1.0 / r2;
    if !ir.is_finite() || ir <= 0.0 {
        return Err(ContactError::InvalidGeometry("curvature"));
    }
    Ok(1.0 / ir)
}
fn chk_f(f: f64) -> Result<(), ContactError> {
    if !f.is_finite() || f < 0.0 {
        return Err(ContactError::InvalidParameter("force"));
    }
    Ok(())
}
fn ychk(vm: f64, sy: f64) -> (f64, YieldStatus) {
    if vm <= 0.0 {
        (f64::INFINITY, YieldStatus::Elastic)
    } else {
        (
            sy / vm,
            if vm > sy {
                YieldStatus::Yielded
            } else {
                YieldStatus::Elastic
            },
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HertzPointResult {
    pub equivalent_modulus_pa: f64,
    pub equivalent_radius_m: f64,
    pub contact_radius_m: f64,
    pub contact_area_m2: f64,
    pub max_pressure_pa: f64,
    pub mean_pressure_pa: f64,
    pub approach_m: f64,
    pub max_shear_pa: f64,
    pub max_shear_depth_m: f64,
    pub max_von_mises_pa: f64,
    pub safety_factor: f64,
    pub yield_status: YieldStatus,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HertzLineResult {
    pub equivalent_modulus_pa: f64,
    pub equivalent_radius_m: f64,
    pub half_width_m: f64,
    pub contact_area_m2: f64,
    pub max_pressure_pa: f64,
    pub mean_pressure_pa: f64,
    pub max_shear_pa: f64,
    pub max_shear_depth_m: f64,
    pub max_von_mises_pa: f64,
    pub safety_factor: f64,
    pub yield_status: YieldStatus,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HertzEllipticalResult {
    pub equivalent_modulus_pa: f64,
    pub semi_major_m: f64,
    pub semi_minor_m: f64,
    pub aspect_ratio_b_over_a: f64,
    pub contact_area_m2: f64,
    pub max_pressure_pa: f64,
    pub mean_pressure_pa: f64,
    pub approach_m: f64,
    pub max_shear_pa: f64,
    pub max_von_mises_pa: f64,
    pub safety_factor: f64,
    pub yield_status: YieldStatus,
}

pub fn hertz_sphere_sphere(
    pair: ElasticPair,
    r1_m: f64,
    r2_m: f64,
    force_n: f64,
) -> Result<HertzPointResult, ContactError> {
    let (e, r) = (pair.effective_modulus()?, eff_r(r1_m, r2_m)?);
    chk_f(force_n)?;
    let a = if force_n <= 0.0 {
        0.0
    } else {
        (3.0 * force_n * r / (4.0 * e)).cbrt()
    };
    let area = PI * a * a;
    let p0 = if a <= 0.0 {
        0.0
    } else {
        3.0 * force_n / (2.0 * area)
    };
    let (safety_factor, yield_status) = ychk(0.62 * p0, pair.yield_pa);
    Ok(HertzPointResult {
        equivalent_modulus_pa: e,
        equivalent_radius_m: r,
        contact_radius_m: a,
        contact_area_m2: area,
        max_pressure_pa: p0,
        mean_pressure_pa: (2.0 / 3.0) * p0,
        approach_m: (a * a) / r,
        max_shear_pa: 0.31 * p0,
        max_shear_depth_m: 0.48 * a,
        max_von_mises_pa: 0.62 * p0,
        safety_factor,
        yield_status,
    })
}
pub fn hertz_cylinder_cylinder(
    pair: ElasticPair,
    r1_m: f64,
    r2_m: f64,
    length_m: f64,
    force_n: f64,
) -> Result<HertzLineResult, ContactError> {
    let (e, r) = (pair.effective_modulus()?, eff_r(r1_m, r2_m)?);
    if !length_m.is_finite() || length_m <= 0.0 {
        return Err(ContactError::InvalidGeometry("length<=0"));
    }
    chk_f(force_n)?;
    let b = if force_n <= 0.0 {
        0.0
    } else {
        (4.0 * force_n * r / (PI * length_m * e)).sqrt()
    };
    let p0 = if b <= 0.0 {
        0.0
    } else {
        2.0 * force_n / (PI * b * length_m)
    };
    let (u, s) = (0.78_f64, 1.0_f64.hypot(0.78));
    let (sx, sz) = (-p0 * ((1.0 + 2.0 * u * u) / s - 2.0 * u), -p0 / s);
    let sy = 0.5 * (pair.nu1 + pair.nu2) * (sx + sz);
    let vm = (0.5 * ((sx - sy).powi(2) + (sy - sz).powi(2) + (sz - sx).powi(2))).sqrt();
    let (safety_factor, yield_status) = ychk(vm, pair.yield_pa);
    Ok(HertzLineResult {
        equivalent_modulus_pa: e,
        equivalent_radius_m: r,
        half_width_m: b,
        contact_area_m2: 2.0 * b * length_m,
        max_pressure_pa: p0,
        mean_pressure_pa: FRAC_PI_4 * p0,
        max_shear_pa: 0.30 * p0,
        max_shear_depth_m: 0.78 * b,
        max_von_mises_pa: vm,
        safety_factor,
        yield_status,
    })
}
fn ellip_ke(m: f64) -> (f64, f64) {
    let (mut a, mut b, mut cs, mut p2) = (1.0_f64, (1.0 - m).sqrt(), 0.5 * m, 1.0_f64);
    for _ in 0..24 {
        let (na, nb, c) = (0.5 * (a + b), (a * b).sqrt(), 0.5 * (a - b));
        cs = p2.mul_add(c * c, cs);
        p2 *= 2.0;
        a = na;
        b = nb;
        if c.abs() <= 1.0e-15 * a {
            break;
        }
    }
    let k = FRAC_PI_2 / a;
    (k, k * (1.0 - cs))
}
fn solve_k(t: f64) -> f64 {
    let (mut lo, mut hi) = (-14.0_f64, -1.0e-9_f64);
    for _ in 0..64 {
        let m = 0.5 * (lo + hi);
        let k2 = m.exp() * m.exp();
        let (kk, ee) = ellip_ke(1.0 - k2);
        if (ee / k2 - kk) / (kk - ee) > t {
            lo = m;
        } else {
            hi = m;
        }
        if (hi - lo).abs() <= 1.0e-14 {
            break;
        }
    }
    (0.5 * (lo + hi)).exp()
}
pub fn hertz_elliptical(
    pair: ElasticPair,
    rx_m: f64,
    ry_m: f64,
    force_n: f64,
) -> Result<HertzEllipticalResult, ContactError> {
    let e = pair.effective_modulus()?;
    if !(rx_m.is_finite() && rx_m > 0.0 && ry_m.is_finite() && ry_m > 0.0) {
        return Err(ContactError::InvalidGeometry("radii<=0"));
    }
    chk_f(force_n)?;
    let (rm, rx) = (rx_m.min(ry_m), rx_m.max(ry_m));
    let (kr, kk, ee) = if (rx - rm) <= 1.0e-13 * rx {
        (1.0, FRAC_PI_2, FRAC_PI_2)
    } else {
        let kr = solve_k(rx / rm);
        let (kk, ee) = ellip_ke(1.0 - kr * kr);
        (kr, kk, ee)
    };
    let a = if force_n <= 0.0 {
        0.0
    } else {
        (3.0 * force_n * ee / (2.0 * PI * e * kr * kr * (0.5 / rx + 0.5 / rm))).cbrt()
    };
    let (b, area) = (kr * a, PI * a * kr * a);
    let p0 = if area <= 0.0 {
        0.0
    } else {
        3.0 * force_n / (2.0 * area)
    };
    let tau = (0.30 + 0.01 * kr) * p0;
    let (safety_factor, yield_status) = ychk(2.0 * tau, pair.yield_pa);
    Ok(HertzEllipticalResult {
        equivalent_modulus_pa: e,
        semi_major_m: a,
        semi_minor_m: b,
        aspect_ratio_b_over_a: kr,
        contact_area_m2: area,
        max_pressure_pa: p0,
        mean_pressure_pa: (2.0 / 3.0) * p0,
        approach_m: (p0 * b / e) * kk,
        max_shear_pa: tau,
        max_von_mises_pa: 2.0 * tau,
        safety_factor,
        yield_status,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactConfig {
    pub max_iterations: usize,
    pub gap_tol: f64,
    pub traction_tol: f64,
    pub penalty_scale: f64,
}
impl Default for ContactConfig {
    fn default() -> Self {
        Self {
            max_iterations: 64,
            gap_tol: 1.0e-11,
            traction_tol: 1.0e-11,
            penalty_scale: 0.9,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct ContactPatch {
    pub gap_0: Vec<f64>,
    pub normal: Vec<[f64; 3]>,
    pub t1: Vec<[f64; 3]>,
    pub t2: Vec<[f64; 3]>,
    pub area_weight: Vec<f64>,
    pub normal_stiffness: Vec<f64>,
    pub tangential_stiffness: Vec<f64>,
    pub mu_coulomb: Vec<f64>,
    pub trial_disp: Vec<[f64; 3]>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ContactPatchSoa {
    pub g_trial: Vec<f64>,
    pub s1_trial: Vec<f64>,
    pub s2_trial: Vec<f64>,
    pub kn: Vec<f64>,
    pub kt: Vec<f64>,
    pub inv_kn: Vec<f64>,
    pub inv_kt: Vec<f64>,
    pub mu: Vec<f64>,
    pub area: Vec<f64>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ContactPatchSolution {
    pub states: Vec<ContactState>,
    pub normal_pressure_pa: Vec<f64>,
    pub tangential_traction: Vec<[f64; 2]>,
    pub final_gap_m: Vec<f64>,
    pub total_normal_force_n: f64,
    pub total_friction_force_n: f64,
    pub peak_pressure_pa: f64,
    pub max_penetration_m: f64,
    pub max_kkt_residual: f64,
    pub open_count: usize,
    pub stick_count: usize,
    pub slip_count: usize,
    pub iterations: usize,
    pub converged: bool,
}

#[inline]
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0].mul_add(b[0], a[1].mul_add(b[1], a[2] * b[2]))
}
fn chk_cfg(c: ContactConfig) -> Result<(), ContactError> {
    let ok = c.max_iterations > 0
        && c.gap_tol.is_finite()
        && c.gap_tol > 0.0
        && c.traction_tol.is_finite()
        && c.traction_tol > 0.0
        && c.penalty_scale.is_finite()
        && c.penalty_scale > 0.0
        && c.penalty_scale < 2.0;
    if ok {
        Ok(())
    } else {
        Err(ContactError::InvalidParameter("invalid config"))
    }
}

impl ContactPatch {
    pub fn to_soa(&self) -> Result<ContactPatchSoa, ContactError> {
        let n = self.gap_0.len();
        if n == 0 {
            return Err(ContactError::EmptyPatch);
        }
        let ok = self.normal.len() == n
            && self.t1.len() == n
            && self.t2.len() == n
            && self.area_weight.len() == n
            && self.normal_stiffness.len() == n
            && self.tangential_stiffness.len() == n
            && self.mu_coulomb.len() == n
            && self.trial_disp.len() == n;
        if !ok {
            return Err(ContactError::LengthMismatch);
        }
        let mut s = ContactPatchSoa {
            g_trial: Vec::with_capacity(n),
            s1_trial: Vec::with_capacity(n),
            s2_trial: Vec::with_capacity(n),
            kn: Vec::with_capacity(n),
            kt: Vec::with_capacity(n),
            inv_kn: Vec::with_capacity(n),
            inv_kt: Vec::with_capacity(n),
            mu: Vec::with_capacity(n),
            area: Vec::with_capacity(n),
        };
        for i in 0..n {
            let (Some(&g0), Some(&nv), Some(&t1), Some(&t2), Some(&u)) = (
                self.gap_0.get(i),
                self.normal.get(i),
                self.t1.get(i),
                self.t2.get(i),
                self.trial_disp.get(i),
            ) else {
                return Err(ContactError::LengthMismatch);
            };
            let (Some(&a), Some(&kn), Some(&kt), Some(&mu)) = (
                self.area_weight.get(i),
                self.normal_stiffness.get(i),
                self.tangential_stiffness.get(i),
                self.mu_coulomb.get(i),
            ) else {
                return Err(ContactError::LengthMismatch);
            };
            if !(g0.is_finite()
                && a.is_finite()
                && a >= 0.0
                && kn.is_finite()
                && kn > 0.0
                && kt.is_finite()
                && kt > 0.0
                && mu.is_finite()
                && mu >= 0.0
                && u.iter().all(|v| v.is_finite()))
            {
                return Err(ContactError::InvalidParameter("patch"));
            }
            s.g_trial.push(g0 + dot3(u, nv));
            s.s1_trial.push(dot3(u, t1));
            s.s2_trial.push(dot3(u, t2));
            s.kn.push(kn);
            s.kt.push(kt);
            s.inv_kn.push(1.0 / kn);
            s.inv_kt.push(1.0 / kt);
            s.mu.push(mu);
            s.area.push(a);
        }
        Ok(s)
    }
}

#[derive(Clone, Copy)]
struct NodeIn {
    gt: f64,
    st1: f64,
    st2: f64,
    rn: f64,
    rt: f64,
    ikn: f64,
    ikt: f64,
    mu: f64,
}
#[derive(Clone, Copy)]
struct NodeSt {
    p: f64,
    t1: f64,
    t2: f64,
    g: f64,
    s1: f64,
    s2: f64,
    slip: bool,
}
#[derive(Clone, Copy)]
enum Conv {
    Ok,
    MaxIter,
}
#[derive(Clone, Copy)]
struct Out {
    p: f64,
    t1: f64,
    t2: f64,
    g: f64,
    state: ContactState,
    it: usize,
    conv: Conv,
}

#[inline]
fn al_step(st: &mut NodeSt, i: NodeIn, c: ContactConfig) -> bool {
    let pn = i.rn.mul_add(-st.g, st.p).max(0.0);
    let ng = pn.mul_add(i.ikn, i.gt);
    let (h1, h2) = (i.rt.mul_add(st.s1, st.t1), i.rt.mul_add(st.s2, st.t2));
    let (lim, n2) = (i.mu * pn, h1.mul_add(h1, h2 * h2));
    let sl = n2 > lim * lim && n2 > 0.0;
    let sc = if sl { lim / n2.sqrt() } else { 1.0 };
    let (nt1, nt2) = (h1 * sc, h2 * sc);
    let ok = (pn - st.p).abs() <= c.traction_tol * pn.max(1.0)
        && (nt1 - st.t1).hypot(nt2 - st.t2) <= c.traction_tol * nt1.hypot(nt2).max(1.0)
        && (-ng).max(0.0) <= c.gap_tol;
    *st = NodeSt {
        p: pn,
        t1: nt1,
        t2: nt2,
        g: ng,
        s1: (-nt1).mul_add(i.ikt, i.st1),
        s2: (-nt2).mul_add(i.ikt, i.st2),
        slip: sl,
    };
    ok
}
#[inline]
fn finish(st: NodeSt, it: usize, conv: Conv) -> Out {
    let state = if st.p <= 0.0 {
        ContactState::Open
    } else if st.slip {
        ContactState::Slip
    } else {
        ContactState::Stick
    };
    Out {
        p: st.p,
        t1: st.t1,
        t2: st.t2,
        g: st.g,
        state,
        it,
        conv,
    }
}
#[inline]
fn solve_k_nodes<const K: usize>(inps: [NodeIn; K], c: ContactConfig) -> [Out; K] {
    let mut sts = inps.map(|i| NodeSt {
        p: 0.0,
        t1: 0.0,
        t2: 0.0,
        g: i.gt,
        s1: i.st1,
        s2: i.st2,
        slip: false,
    });
    let (mut it, mut conv) = (0usize, Conv::MaxIter);
    for k in 1..=c.max_iterations {
        it = k;
        let mut done = true;
        for (st, &i) in sts.iter_mut().zip(&inps) {
            done &= al_step(st, i, c);
        }
        if done {
            conv = Conv::Ok;
            break;
        }
    }
    sts.map(|st| finish(st, it, conv))
}

struct Acc {
    states: Vec<ContactState>,
    pn: Vec<f64>,
    tt: Vec<[f64; 2]>,
    fg: Vec<f64>,
    fn_s: f64,
    ft_s: f64,
    pk: f64,
    pen: f64,
    kkt: f64,
    op: usize,
    st: usize,
    sl: usize,
    it: usize,
    ok: bool,
}
impl Acc {
    fn new(n: usize) -> Self {
        Self {
            states: Vec::with_capacity(n),
            pn: Vec::with_capacity(n),
            tt: Vec::with_capacity(n),
            fg: Vec::with_capacity(n),
            fn_s: 0.0,
            ft_s: 0.0,
            pk: 0.0,
            pen: 0.0,
            kkt: 0.0,
            op: 0,
            st: 0,
            sl: 0,
            it: 0,
            ok: true,
        }
    }
    fn push(&mut self, o: Out, a: f64) {
        self.states.push(o.state);
        self.pn.push(o.p);
        self.tt.push([o.t1, o.t2]);
        self.fg.push(o.g);
        self.fn_s = o.p.mul_add(a, self.fn_s);
        self.ft_s = o.t1.hypot(o.t2).mul_add(a, self.ft_s);
        self.pk = self.pk.max(o.p);
        self.pen = self.pen.max((-o.g).max(0.0));
        self.kkt = self.kkt.max((o.p * o.g).abs());
        match o.state {
            ContactState::Open => self.op += 1,
            ContactState::Stick => self.st += 1,
            ContactState::Slip => self.sl += 1,
        }
        self.it = self.it.max(o.it);
        self.ok &= matches!(o.conv, Conv::Ok);
    }
}

fn read_in(s: &ContactPatchSoa, j: usize, al: f64) -> Option<NodeIn> {
    Some(NodeIn {
        gt: *s.g_trial.get(j)?,
        st1: *s.s1_trial.get(j)?,
        st2: *s.s2_trial.get(j)?,
        rn: al * *s.kn.get(j)?,
        rt: al * *s.kt.get(j)?,
        ikn: *s.inv_kn.get(j)?,
        ikt: *s.inv_kt.get(j)?,
        mu: *s.mu.get(j)?,
    })
}
pub fn solve_contact_patch_soa(
    soa: &ContactPatchSoa,
    cfg: ContactConfig,
) -> Result<ContactPatchSolution, ContactError> {
    chk_cfg(cfg)?;
    let n = soa.g_trial.len();
    if n == 0 {
        return Err(ContactError::EmptyPatch);
    }
    let ok = soa.s1_trial.len() == n
        && soa.s2_trial.len() == n
        && soa.kn.len() == n
        && soa.kt.len() == n
        && soa.inv_kn.len() == n
        && soa.inv_kt.len() == n
        && soa.mu.len() == n
        && soa.area.len() == n;
    if !ok {
        return Err(ContactError::LengthMismatch);
    }
    let (al, mut acc, mut i) = (cfg.penalty_scale, Acc::new(n), 0usize);
    while i + 4 <= n {
        let inps = [
            read_in(soa, i, al).ok_or(ContactError::LengthMismatch)?,
            read_in(soa, i + 1, al).ok_or(ContactError::LengthMismatch)?,
            read_in(soa, i + 2, al).ok_or(ContactError::LengthMismatch)?,
            read_in(soa, i + 3, al).ok_or(ContactError::LengthMismatch)?,
        ];
        for (k, o) in solve_k_nodes::<4>(inps, cfg).into_iter().enumerate() {
            acc.push(o, soa.area.get(i + k).copied().unwrap_or(0.0));
        }
        i += 4;
    }
    while i < n {
        let inp = read_in(soa, i, al).ok_or(ContactError::LengthMismatch)?;
        let a = soa
            .area
            .get(i)
            .copied()
            .ok_or(ContactError::LengthMismatch)?;
        if let Some(&o) = solve_k_nodes::<1>([inp], cfg).first() {
            acc.push(o, a);
        }
        i += 1;
    }
    Ok(ContactPatchSolution {
        states: acc.states,
        normal_pressure_pa: acc.pn,
        tangential_traction: acc.tt,
        final_gap_m: acc.fg,
        total_normal_force_n: acc.fn_s,
        total_friction_force_n: acc.ft_s,
        peak_pressure_pa: acc.pk,
        max_penetration_m: acc.pen,
        max_kkt_residual: acc.kkt,
        open_count: acc.op,
        stick_count: acc.st,
        slip_count: acc.sl,
        iterations: acc.it,
        converged: acc.ok,
    })
}

pub fn solve_contact_patch(
    patch: &ContactPatch,
    cfg: ContactConfig,
) -> Result<ContactPatchSolution, ContactError> {
    solve_contact_patch_soa(&patch.to_soa()?, cfg)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeldSpec {
    pub weld_type: WeldType,
    pub fat_override: Option<FatClass>,
    pub leg_mm: f64,
    pub length_mm: f64,
    pub plate_thickness_mm: f64,
    pub normal_force_n: f64,
    pub shear_parallel_n: f64,
    pub shear_perp_n: f64,
    pub stress_range_mpa: f64,
    pub gamma_m: f64,
    pub scf: f64,
    pub thickness_exponent: Option<f64>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeldEvaluation {
    pub fat_class: FatClass,
    pub throat_mm: f64,
    pub throat_area_mm2: f64,
    pub normal_stress_mpa: f64,
    pub shear_parallel_mpa: f64,
    pub shear_perp_mpa: f64,
    pub resultant_stress_mpa: f64,
    pub equivalent_vm_mpa: f64,
    pub thickness_factor: f64,
    pub effective_fat_mpa: f64,
    pub hot_spot_stress_range_mpa: f64,
    pub fatigue_life_cycles: f64,
}

pub fn evaluate_weld_joint(s: WeldSpec) -> Result<WeldEvaluation, ContactError> {
    let ok = s.length_mm.is_finite()
        && s.length_mm > 0.0
        && s.plate_thickness_mm.is_finite()
        && s.plate_thickness_mm > 0.0
        && s.leg_mm.is_finite()
        && s.leg_mm >= 0.0
        && s.gamma_m.is_finite()
        && s.gamma_m > 0.0
        && s.scf.is_finite()
        && s.scf > 0.0
        && s.stress_range_mpa.is_finite()
        && s.stress_range_mpa >= 0.0;
    if !ok {
        return Err(ContactError::InvalidParameter("weld spec"));
    }
    let throat_mm = match s.weld_type {
        WeldType::ButtFullPen => s.plate_thickness_mm,
        _ if s.leg_mm <= 0.0 => return Err(ContactError::InvalidGeometry("leg<=0")),
        _ => FRAC_1_SQRT_2 * s.leg_mm,
    };
    let area = throat_mm * s.length_mm;
    let (sn, tp, tr) = (
        s.normal_force_n / area,
        s.shear_parallel_n / area,
        s.shear_perp_n / area,
    );
    let fat_class = s
        .fat_override
        .unwrap_or_else(|| s.weld_type.default_fat_class());
    let exp_n = s
        .thickness_exponent
        .unwrap_or_else(|| s.weld_type.default_thickness_exponent());
    if !exp_n.is_finite() || exp_n < 0.0 {
        return Err(ContactError::InvalidParameter("exp<0"));
    }
    let tf = if s.plate_thickness_mm > 25.0 {
        (25.0 / s.plate_thickness_mm).powf(exp_n)
    } else {
        1.0
    };
    let ef = fat_class.value_mpa() * tf;
    let (ds_hs, ds_eff) = (
        s.stress_range_mpa * s.scf,
        s.gamma_m * s.stress_range_mpa * s.scf,
    );
    let life = if ds_eff <= 0.0 {
        f64::INFINITY
    } else {
        let dk = ef * (2.0e6_f64 / 1.0e7_f64).cbrt();
        if ds_eff >= dk {
            2.0e6 * (ef / ds_eff).powi(3)
        } else {
            1.0e7 * (dk / ds_eff).powi(5)
        }
    };
    Ok(WeldEvaluation {
        fat_class,
        throat_mm,
        throat_area_mm2: area,
        normal_stress_mpa: sn,
        shear_parallel_mpa: tp,
        shear_perp_mpa: tr,
        resultant_stress_mpa: (sn * sn + tp * tp + tr * tr).sqrt(),
        equivalent_vm_mpa: (sn * sn + 3.0 * (tp * tp + tr * tr)).sqrt(),
        thickness_factor: tf,
        effective_fat_mpa: ef,
        hot_spot_stress_range_mpa: ds_hs,
        fatigue_life_cycles: life,
    })
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinersResult {
    pub cumulative_damage: f64,
    pub remaining_life_factor: f64,
    pub status: FatigueStatus,
}
pub fn miners_damage(bins: &[(f64, f64)]) -> Result<MinersResult, ContactError> {
    if bins.is_empty() {
        return Err(ContactError::EmptyPatch);
    }
    let mut sum = 0.0_f64;
    for &(n_i, cap) in bins {
        if !(n_i.is_finite() && n_i >= 0.0 && cap.is_finite() && cap > 0.0) {
            return Err(ContactError::InvalidParameter("miner bin"));
        }
        sum += n_i / cap;
    }
    if !sum.is_finite() {
        return Err(ContactError::NonFiniteResult);
    }
    Ok(MinersResult {
        cumulative_damage: sum,
        remaining_life_factor: if sum > 0.0 { 1.0 / sum } else { f64::INFINITY },
        status: if sum <= 1.0 {
            FatigueStatus::Pass
        } else {
            FatigueStatus::Fail
        },
    })
}

#[cfg(test)]
#[path = "contact.test.rs"]
mod tests;
