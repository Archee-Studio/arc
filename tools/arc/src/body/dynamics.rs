use thiserror::Error;

#[cfg(test)]
#[path = "dynamics.test.rs"]
mod tests;

type V3 = [f64; 3];
type V6 = [f64; 6];
type M3 = [f64; 9];
type S3 = [f64; 6];

#[derive(Clone, Debug, PartialEq, Error)]
pub enum DynamicsError {
    #[error("non-finite: {0}")]
    NonFiniteInput(&'static str),
    #[error("invalid: {0}")]
    InvalidParameter(&'static str),
    #[error("bad parent {parent} for {link}")]
    InvalidParent { link: usize, parent: usize },
    #[error("len {got} != {expected}")]
    DimensionMismatch { expected: usize, got: usize },
    #[error("non-SPD pivot {index} ({value:.3e})")]
    NotPositiveDefinite { index: usize, value: f64 },
    #[error("empty chain")]
    EmptyChain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointAxis {
    RevoluteX,
    RevoluteY,
    RevoluteZ,
    PrismaticX,
    PrismaticY,
    PrismaticZ,
}

impl JointAxis {
    #[inline]
    #[must_use]
    pub const fn motion_subspace(self) -> V6 {
        match self {
            Self::RevoluteX => [1., 0., 0., 0., 0., 0.],
            Self::RevoluteY => [0., 1., 0., 0., 0., 0.],
            Self::RevoluteZ => [0., 0., 1., 0., 0., 0.],
            Self::PrismaticX => [0., 0., 0., 1., 0., 0.],
            Self::PrismaticY => [0., 0., 0., 0., 1., 0.],
            Self::PrismaticZ => [0., 0., 0., 0., 0., 1.],
        }
    }
    #[inline]
    #[must_use]
    pub const fn dot_spatial(self, v: V6) -> f64 {
        match self {
            Self::RevoluteX => v[0],
            Self::RevoluteY => v[1],
            Self::RevoluteZ => v[2],
            Self::PrismaticX => v[3],
            Self::PrismaticY => v[4],
            Self::PrismaticZ => v[5],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialXform {
    pub rot: M3,
    pub pos: V3,
}

const EYE3: M3 = [1., 0., 0., 0., 1., 0., 0., 0., 1.];

impl SpatialXform {
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            rot: EYE3,
            pos: [0.; 3],
        }
    }
    #[must_use]
    pub const fn from_translation(pos: V3) -> Self {
        Self { rot: EYE3, pos }
    }
    #[inline]
    #[must_use]
    pub fn compose_joint(self, axis: JointAxis, q: f64) -> Self {
        let [e0, e1, e2, e3, e4, e5, e6, e7, e8] = self.rot;
        let [r0, r1, r2] = self.pos;
        match axis {
            JointAxis::RevoluteX => {
                let (s, c) = q.sin_cos();
                Self {
                    rot: [
                        e0,
                        e1,
                        e2,
                        c * e3 + s * e6,
                        c * e4 + s * e7,
                        c * e5 + s * e8,
                        c * e6 - s * e3,
                        c * e7 - s * e4,
                        c * e8 - s * e5,
                    ],
                    pos: self.pos,
                }
            }
            JointAxis::RevoluteY => {
                let (s, c) = q.sin_cos();
                Self {
                    rot: [
                        c * e0 - s * e6,
                        c * e1 - s * e7,
                        c * e2 - s * e8,
                        e3,
                        e4,
                        e5,
                        s * e0 + c * e6,
                        s * e1 + c * e7,
                        s * e2 + c * e8,
                    ],
                    pos: self.pos,
                }
            }
            JointAxis::RevoluteZ => {
                let (s, c) = q.sin_cos();
                Self {
                    rot: [
                        c * e0 + s * e3,
                        c * e1 + s * e4,
                        c * e2 + s * e5,
                        c * e3 - s * e0,
                        c * e4 - s * e1,
                        c * e5 - s * e2,
                        e6,
                        e7,
                        e8,
                    ],
                    pos: self.pos,
                }
            }
            JointAxis::PrismaticX => Self {
                rot: self.rot,
                pos: [r0 + q * e0, r1 + q * e1, r2 + q * e2],
            },
            JointAxis::PrismaticY => Self {
                rot: self.rot,
                pos: [r0 + q * e3, r1 + q * e4, r2 + q * e5],
            },
            JointAxis::PrismaticZ => Self {
                rot: self.rot,
                pos: [r0 + q * e6, r1 + q * e7, r2 + q * e8],
            },
        }
    }
    #[inline]
    #[must_use]
    pub const fn compose(self, inner: Self) -> Self {
        Self {
            rot: mm3(self.rot, inner.rot),
            pos: add3(inner.pos, mtv3(inner.rot, self.pos)),
        }
    }
    #[inline]
    #[must_use]
    pub const fn apply_motion(self, v: V6) -> V6 {
        let w = [v[0], v[1], v[2]];
        let wo = mv3(self.rot, w);
        let vo = mv3(self.rot, sub3([v[3], v[4], v[5]], cr3(self.pos, w)));
        [wo[0], wo[1], wo[2], vo[0], vo[1], vo[2]]
    }
    #[inline]
    #[must_use]
    pub const fn apply_force_transpose(self, f: V6) -> V6 {
        let fo = mtv3(self.rot, [f[3], f[4], f[5]]);
        let no = add3(mtv3(self.rot, [f[0], f[1], f[2]]), cr3(self.pos, fo));
        [no[0], no[1], no[2], fo[0], fo[1], fo[2]]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialInertia {
    pub mass: f64,
    pub h: V3,
    pub i_origin: S3,
}

impl SpatialInertia {
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            mass: 0.,
            h: [0.; 3],
            i_origin: [0.; 6],
        }
    }
    #[must_use]
    pub fn from_com(mass: f64, com: V3, ic: S3) -> Self {
        let [cx, cy, cz] = com;
        let c2 = cx * cx + cy * cy + cz * cz;
        Self {
            mass,
            h: [mass * cx, mass * cy, mass * cz],
            i_origin: [
                ic[0] + mass * (c2 - cx * cx),
                ic[1] - mass * cx * cy,
                ic[2] - mass * cx * cz,
                ic[3] + mass * (c2 - cy * cy),
                ic[4] - mass * cy * cz,
                ic[5] + mass * (c2 - cz * cz),
            ],
        }
    }
    #[inline]
    #[must_use]
    pub const fn add(self, o: Self) -> Self {
        let ([a0, a1, a2, a3, a4, a5], [b0, b1, b2, b3, b4, b5]) = (self.i_origin, o.i_origin);
        Self {
            mass: self.mass + o.mass,
            h: add3(self.h, o.h),
            i_origin: [a0 + b0, a1 + b1, a2 + b2, a3 + b3, a4 + b4, a5 + b5],
        }
    }
    #[inline]
    #[must_use]
    pub const fn apply(self, v: V6) -> V6 {
        let (w, l) = ([v[0], v[1], v[2]], [v[3], v[4], v[5]]);
        let n = add3(sv3(self.i_origin, w), cr3(self.h, l));
        let f = sub3(sc3(l, self.mass), cr3(self.h, w));
        [n[0], n[1], n[2], f[0], f[1], f[2]]
    }
    #[inline]
    #[must_use]
    pub const fn mul_axis(self, axis: JointAxis) -> V6 {
        let ([hx, hy, hz], [i0, i1, i2, i3, i4, i5], m) = (self.h, self.i_origin, self.mass);
        match axis {
            JointAxis::RevoluteX => [i0, i1, i2, 0., -hz, hy],
            JointAxis::RevoluteY => [i1, i3, i4, hz, 0., -hx],
            JointAxis::RevoluteZ => [i2, i4, i5, -hy, hx, 0.],
            JointAxis::PrismaticX => [0., hz, -hy, m, 0., 0.],
            JointAxis::PrismaticY => [-hz, 0., hx, 0., m, 0.],
            JointAxis::PrismaticZ => [hy, -hx, 0., 0., 0., m],
        }
    }
    #[inline]
    #[must_use]
    pub const fn transform_to_parent(self, x: SpatialXform) -> Self {
        let p = mtv3(x.rot, self.h);
        let [i0, i1, i2, i3, i4, i5] = sct3(x.rot, self.i_origin);
        let ([rx, ry, rz], [px, py, pz], m) = (x.pos, p, self.mass);
        let (rp, r2) = (rx * px + ry * py + rz * pz, rx * rx + ry * ry + rz * rz);
        Self {
            mass: m,
            h: add3(p, sc3(x.pos, m)),
            i_origin: [
                i0 + 2. * (rp - rx * px) + m * (r2 - rx * rx),
                i1 - (rx * py + ry * px) - m * rx * ry,
                i2 - (rx * pz + rz * px) - m * rx * rz,
                i3 + 2. * (rp - ry * py) + m * (r2 - ry * ry),
                i4 - (ry * pz + rz * py) - m * ry * rz,
                i5 + 2. * (rp - rz * pz) + m * (r2 - rz * rz),
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigidLink {
    pub parent: Option<usize>,
    pub joint: JointAxis,
    pub x_tree: SpatialXform,
    pub inertia: SpatialInertia,
    pub viscous_damping: f64,
    pub coulomb_friction: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnergyBalance {
    pub kinetic_j: f64,
    pub potential_j: f64,
    pub total_j: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct RneaOutput {
    pub tau: Vec<f64>,
    pub energy: EnergyBalance,
}

#[derive(Clone, Debug, Default)]
pub struct DynamicsWorkspace {
    x_up: Vec<SpatialXform>,
    x_world: Vec<SpatialXform>,
    v: Vec<V6>,
    a: Vec<V6>,
    f: Vec<V6>,
    ic: Vec<SpatialInertia>,
    pub tau: Vec<f64>,
    pub bias_tau: Vec<f64>,
    pub mass_matrix: Vec<f64>,
    chol: Vec<f64>,
    rhs: Vec<f64>,
    y: Vec<f64>,
}

impl DynamicsWorkspace {
    #[must_use]
    pub fn new(dof: usize) -> Self {
        let mut ws = Self::default();
        ws.resize(dof);
        ws
    }
    pub fn resize(&mut self, dof: usize) {
        if self.tau.len() == dof {
            return;
        }
        self.x_up.resize(dof, SpatialXform::identity());
        self.x_world.resize(dof, SpatialXform::identity());
        self.v.resize(dof, [0.; 6]);
        self.a.resize(dof, [0.; 6]);
        self.f.resize(dof, [0.; 6]);
        self.ic.resize(dof, SpatialInertia::zero());
        self.tau.resize(dof, 0.);
        self.bias_tau.resize(dof, 0.);
        self.mass_matrix.resize(dof * dof, 0.);
        self.chol.resize(dof * dof, 0.);
        self.rhs.resize(dof, 0.);
        self.y.resize(dof, 0.);
    }
}

#[inline]
#[must_use]
pub const fn cross_motion(v: V6, u: V6) -> V6 {
    let (wv, wu) = ([v[0], v[1], v[2]], [u[0], u[1], u[2]]);
    let a = cr3(wv, wu);
    let l = add3(cr3(wv, [u[3], u[4], u[5]]), cr3([v[3], v[4], v[5]], wu));
    [a[0], a[1], a[2], l[0], l[1], l[2]]
}
#[inline]
#[must_use]
pub const fn cross_force(v: V6, f: V6) -> V6 {
    let (wv, ff) = ([v[0], v[1], v[2]], [f[3], f[4], f[5]]);
    let a = add3(cr3(wv, [f[0], f[1], f[2]]), cr3([v[3], v[4], v[5]], ff));
    let l = cr3(wv, ff);
    [a[0], a[1], a[2], l[0], l[1], l[2]]
}

fn validate_links(links: &[RigidLink]) -> Result<(), DynamicsError> {
    if links.is_empty() {
        return Err(DynamicsError::EmptyChain);
    }
    for (idx, link) in links.iter().enumerate() {
        if let Some(p) = link.parent
            && p >= idx
        {
            return Err(DynamicsError::InvalidParent {
                link: idx,
                parent: p,
            });
        }
        if !link.inertia.mass.is_finite() || link.inertia.mass < 0. {
            return Err(DynamicsError::InvalidParameter("mass"));
        }
        if !link.viscous_damping.is_finite() || !link.coulomb_friction.is_finite() {
            return Err(DynamicsError::NonFiniteInput("friction"));
        }
    }
    Ok(())
}
fn check_len(s: &[f64], expected: usize) -> Result<(), DynamicsError> {
    if s.len() != expected {
        return Err(DynamicsError::DimensionMismatch {
            expected,
            got: s.len(),
        });
    }
    Ok(())
}
#[derive(Clone, Copy)]
enum OutSlot {
    Tau,
    Bias,
}

fn rnea_forward(
    links: &[RigidLink],
    q: &[f64],
    qd: &[f64],
    qdd: Option<&[f64]>,
    g: V3,
    ws: &mut DynamicsWorkspace,
) -> EnergyBalance {
    let a_base = [0., 0., 0., -g[0], -g[1], -g[2]];
    let (mut ke, mut pe) = (0., 0.);
    for (i, lk) in links.iter().enumerate() {
        let (qi, qdi) = (
            q.get(i).copied().unwrap_or(0.),
            qd.get(i).copied().unwrap_or(0.),
        );
        let qddi = qdd.and_then(|s| s.get(i).copied()).unwrap_or(0.);
        let xu = lk.x_tree.compose_joint(lk.joint, qi);
        let (vp, ap, xwp) = match lk.parent {
            Some(p) => (
                ws.v.get(p).copied().unwrap_or([0.; 6]),
                ws.a.get(p).copied().unwrap_or(a_base),
                ws.x_world
                    .get(p)
                    .copied()
                    .unwrap_or(SpatialXform::identity()),
            ),
            None => ([0.; 6], a_base, SpatialXform::identity()),
        };
        let xw = xu.compose(xwp);
        let s = lk.joint.motion_subspace();
        let vj = sc6(s, qdi);
        let vi = add6(xu.apply_motion(vp), vj);
        let ai = add6(
            add6(xu.apply_motion(ap), sc6(s, qddi)),
            cross_motion(vi, vj),
        );
        let iv = lk.inertia.apply(vi);
        let fi = add6(lk.inertia.apply(ai), cross_force(vi, iv));
        ke += 0.5 * dot6(vi, iv);
        pe -= dot3(
            g,
            add3(sc3(xw.pos, lk.inertia.mass), mtv3(xw.rot, lk.inertia.h)),
        );
        if let Some(sl) = ws.x_up.get_mut(i) {
            *sl = xu;
        }
        if let Some(sl) = ws.x_world.get_mut(i) {
            *sl = xw;
        }
        if let Some(sl) = ws.v.get_mut(i) {
            *sl = vi;
        }
        if let Some(sl) = ws.a.get_mut(i) {
            *sl = ai;
        }
        if let Some(sl) = ws.f.get_mut(i) {
            *sl = fi;
        }
    }
    EnergyBalance {
        kinetic_j: ke,
        potential_j: pe,
        total_j: ke + pe,
    }
}

fn rnea_backward(links: &[RigidLink], qd: &[f64], ws: &mut DynamicsWorkspace, out: OutSlot) {
    for i in (0..links.len()).rev() {
        let Some(link) = links.get(i) else { continue };
        let fi = ws.f.get(i).copied().unwrap_or([0.; 6]);
        let qdi = qd.get(i).copied().unwrap_or(0.);
        let c = if qdi > 0. {
            link.coulomb_friction
        } else if qdi < 0. {
            -link.coulomb_friction
        } else {
            0.
        };
        let dst = match out {
            OutSlot::Tau => &mut ws.tau,
            OutSlot::Bias => &mut ws.bias_tau,
        };
        if let Some(sl) = dst.get_mut(i) {
            *sl = link.joint.dot_spatial(fi) + link.viscous_damping * qdi + c;
        }
        if let Some(p) = link.parent {
            let fp = ws
                .x_up
                .get(i)
                .copied()
                .unwrap_or(SpatialXform::identity())
                .apply_force_transpose(fi);
            if let Some(sl) = ws.f.get_mut(p) {
                *sl = add6(*sl, fp);
            }
        }
    }
}

pub fn rnea_into(
    links: &[RigidLink],
    q: &[f64],
    qd: &[f64],
    qdd: &[f64],
    gravity: V3,
    ws: &mut DynamicsWorkspace,
) -> Result<EnergyBalance, DynamicsError> {
    let n = links.len();
    validate_links(links)?;
    check_len(q, n)?;
    check_len(qd, n)?;
    check_len(qdd, n)?;
    ws.resize(n);
    let e = rnea_forward(links, q, qd, Some(qdd), gravity, ws);
    rnea_backward(links, qd, ws, OutSlot::Tau);
    Ok(e)
}
pub fn rnea(
    links: &[RigidLink],
    q: &[f64],
    qd: &[f64],
    qdd: &[f64],
    gravity: V3,
) -> Result<RneaOutput, DynamicsError> {
    let mut ws = DynamicsWorkspace::new(links.len());
    let energy = rnea_into(links, q, qd, qdd, gravity, &mut ws)?;
    Ok(RneaOutput {
        tau: ws.tau,
        energy,
    })
}

fn crba_cached(links: &[RigidLink], ws: &mut DynamicsWorkspace) {
    let n = links.len();
    ws.mass_matrix.fill(0.);
    for (i, link) in links.iter().enumerate() {
        if let Some(sl) = ws.ic.get_mut(i) {
            *sl = link.inertia;
        }
    }
    for i in (0..n).rev() {
        let Some(li) = links.get(i) else { continue };
        let ici = ws.ic.get(i).copied().unwrap_or(SpatialInertia::zero());
        if let Some(p) = li.parent {
            let sh = ici
                .transform_to_parent(ws.x_up.get(i).copied().unwrap_or(SpatialXform::identity()));
            if let Some(sl) = ws.ic.get_mut(p) {
                *sl = sl.add(sh);
            }
        }
        let mut fc = ici.mul_axis(li.joint);
        if let Some(sl) = ws.mass_matrix.get_mut(i * n + i) {
            *sl = li.joint.dot_spatial(fc);
        }
        let mut j = i;
        while let Some(p) = links.get(j).and_then(|l| l.parent) {
            fc = ws
                .x_up
                .get(j)
                .copied()
                .unwrap_or(SpatialXform::identity())
                .apply_force_transpose(fc);
            j = p;
            if let Some(lj) = links.get(j) {
                let v = lj.joint.dot_spatial(fc);
                if let Some(sl) = ws.mass_matrix.get_mut(i * n + j) {
                    *sl = v;
                }
                if let Some(sl) = ws.mass_matrix.get_mut(j * n + i) {
                    *sl = v;
                }
            }
        }
    }
}

pub fn crba_into(
    links: &[RigidLink],
    q: &[f64],
    ws: &mut DynamicsWorkspace,
) -> Result<(), DynamicsError> {
    let n = links.len();
    validate_links(links)?;
    check_len(q, n)?;
    ws.resize(n);
    for (i, link) in links.iter().enumerate() {
        if let Some(sl) = ws.x_up.get_mut(i) {
            *sl = link
                .x_tree
                .compose_joint(link.joint, q.get(i).copied().unwrap_or(0.));
        }
    }
    crba_cached(links, ws);
    Ok(())
}
pub fn crba(links: &[RigidLink], q: &[f64]) -> Result<Vec<f64>, DynamicsError> {
    let mut ws = DynamicsWorkspace::new(links.len());
    crba_into(links, q, &mut ws)?;
    Ok(ws.mass_matrix)
}

fn cholesky_solve(
    n: usize,
    mat: &[f64],
    rhs: &[f64],
    chol: &mut [f64],
    y: &mut [f64],
    out: &mut [f64],
) -> Result<(), DynamicsError> {
    chol.fill(0.);
    for i in 0..n {
        for j in 0..=i {
            let mut s = mat.get(i * n + j).copied().unwrap_or(0.);
            for k in 0..j {
                s -= chol.get(i * n + k).copied().unwrap_or(0.)
                    * chol.get(j * n + k).copied().unwrap_or(0.);
            }
            if i == j {
                if !s.is_finite() || s <= 0. {
                    return Err(DynamicsError::NotPositiveDefinite { index: i, value: s });
                }
                if let Some(sl) = chol.get_mut(i * n + i) {
                    *sl = s.sqrt();
                }
            } else {
                let d = chol.get(j * n + j).copied().unwrap_or(1.);
                if let Some(sl) = chol.get_mut(i * n + j) {
                    *sl = s / d;
                }
            }
        }
    }
    for i in 0..n {
        let mut s = rhs.get(i).copied().unwrap_or(0.);
        for k in 0..i {
            s -= chol.get(i * n + k).copied().unwrap_or(0.) * y.get(k).copied().unwrap_or(0.);
        }
        if let Some(sl) = y.get_mut(i) {
            *sl = s / chol.get(i * n + i).copied().unwrap_or(1.);
        }
    }
    for i in (0..n).rev() {
        let mut s = y.get(i).copied().unwrap_or(0.);
        for k in (i + 1)..n {
            s -= chol.get(k * n + i).copied().unwrap_or(0.) * out.get(k).copied().unwrap_or(0.);
        }
        if let Some(sl) = out.get_mut(i) {
            *sl = s / chol.get(i * n + i).copied().unwrap_or(1.);
        }
    }
    Ok(())
}

pub fn forward_dynamics_into(
    links: &[RigidLink],
    q: &[f64],
    qd: &[f64],
    tau: &[f64],
    gravity: V3,
    ws: &mut DynamicsWorkspace,
    qdd_out: &mut [f64],
) -> Result<(), DynamicsError> {
    let n = links.len();
    validate_links(links)?;
    check_len(q, n)?;
    check_len(qd, n)?;
    check_len(tau, n)?;
    check_len(qdd_out, n)?;
    ws.resize(n);
    rnea_forward(links, q, qd, None, gravity, ws);
    rnea_backward(links, qd, ws, OutSlot::Bias);
    crba_cached(links, ws);
    for i in 0..n {
        let d = tau.get(i).copied().unwrap_or(0.) - ws.bias_tau.get(i).copied().unwrap_or(0.);
        if let Some(sl) = ws.rhs.get_mut(i) {
            *sl = d;
        }
    }
    cholesky_solve(
        n,
        &ws.mass_matrix,
        &ws.rhs,
        &mut ws.chol,
        &mut ws.y,
        qdd_out,
    )
}
pub fn forward_dynamics(
    links: &[RigidLink],
    q: &[f64],
    qd: &[f64],
    tau: &[f64],
    gravity: V3,
) -> Result<Vec<f64>, DynamicsError> {
    let mut ws = DynamicsWorkspace::new(links.len());
    let mut qdd = vec![0.; links.len()];
    forward_dynamics_into(links, q, qd, tau, gravity, &mut ws, &mut qdd)?;
    Ok(qdd)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PidState {
    Fresh,
    Running,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiscretePid {
    pub kp: f64,
    pub ki: f64,
    pub kd: f64,
    pub filter_tau_s: f64,
    pub out_min: f64,
    pub out_max: f64,
    integral: f64,
    prev_error: f64,
    prev_deriv: f64,
    state: PidState,
}
impl DiscretePid {
    #[must_use]
    pub const fn new(
        kp: f64,
        ki: f64,
        kd: f64,
        filter_tau_s: f64,
        out_min: f64,
        out_max: f64,
    ) -> Self {
        Self {
            kp,
            ki,
            kd,
            filter_tau_s,
            out_min,
            out_max,
            integral: 0.,
            prev_error: 0.,
            prev_deriv: 0.,
            state: PidState::Fresh,
        }
    }
    pub const fn reset(&mut self) {
        self.integral = 0.;
        self.prev_error = 0.;
        self.prev_deriv = 0.;
        self.state = PidState::Fresh;
    }
    pub fn step(&mut self, setpoint: f64, measured: f64, dt_s: f64) -> Result<f64, DynamicsError> {
        if !setpoint.is_finite() || !measured.is_finite() || !dt_s.is_finite() || dt_s <= 0. {
            return Err(DynamicsError::NonFiniteInput("pid"));
        }
        let err = setpoint - measured;
        let deriv = match self.state {
            PidState::Fresh => 0.,
            PidState::Running => {
                let a = if self.filter_tau_s > 0. {
                    self.filter_tau_s / (self.filter_tau_s + dt_s)
                } else {
                    0.
                };
                a * self.prev_deriv + (1. - a) * (err - self.prev_error) / dt_s
            }
        };
        let ci = self.integral + err * dt_s;
        let u = self.kp * err + self.ki * ci + self.kd * deriv;
        if !(u > self.out_max && err > 0.) && !(u < self.out_min && err < 0.) {
            self.integral = ci;
        }
        self.prev_error = err;
        self.prev_deriv = deriv;
        self.state = PidState::Running;
        Ok(u.clamp(self.out_min, self.out_max))
    }
}

pub fn design_second_order_pid(
    j: f64,
    b: f64,
    wn: f64,
    zeta: f64,
    pole_ratio: f64,
    out_limit: f64,
) -> Result<DiscretePid, DynamicsError> {
    if !j.is_finite()
        || j <= 0.
        || !b.is_finite()
        || !wn.is_finite()
        || wn <= 0.
        || !zeta.is_finite()
        || zeta <= 0.
        || !pole_ratio.is_finite()
        || pole_ratio < 0.
        || !out_limit.is_finite()
        || out_limit <= 0.
    {
        return Err(DynamicsError::InvalidParameter("pid design"));
    }
    let (p, wn2) = (pole_ratio * wn, wn * wn);
    Ok(DiscretePid::new(
        j * (wn2 + 2. * zeta * wn * p),
        j * wn2 * p,
        j * (2. * zeta * wn + p) - b,
        1. / (10. * wn),
        -out_limit,
        out_limit,
    ))
}

#[inline]
const fn add3(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
const fn sub3(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
const fn sc3(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
const fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
const fn cr3(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
#[inline]
const fn add6(a: V6, b: V6) -> V6 {
    [
        a[0] + b[0],
        a[1] + b[1],
        a[2] + b[2],
        a[3] + b[3],
        a[4] + b[4],
        a[5] + b[5],
    ]
}
#[inline]
const fn sc6(a: V6, s: f64) -> V6 {
    [a[0] * s, a[1] * s, a[2] * s, a[3] * s, a[4] * s, a[5] * s]
}
#[inline]
const fn dot6(a: V6, b: V6) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3] + a[4] * b[4] + a[5] * b[5]
}
#[inline]
const fn mv3(m: M3, v: V3) -> V3 {
    [
        m[0] * v[0] + m[1] * v[1] + m[2] * v[2],
        m[3] * v[0] + m[4] * v[1] + m[5] * v[2],
        m[6] * v[0] + m[7] * v[1] + m[8] * v[2],
    ]
}
#[inline]
const fn mtv3(m: M3, v: V3) -> V3 {
    [
        m[0] * v[0] + m[3] * v[1] + m[6] * v[2],
        m[1] * v[0] + m[4] * v[1] + m[7] * v[2],
        m[2] * v[0] + m[5] * v[1] + m[8] * v[2],
    ]
}
#[inline]
const fn mm3(a: M3, b: M3) -> M3 {
    [
        a[0] * b[0] + a[1] * b[3] + a[2] * b[6],
        a[0] * b[1] + a[1] * b[4] + a[2] * b[7],
        a[0] * b[2] + a[1] * b[5] + a[2] * b[8],
        a[3] * b[0] + a[4] * b[3] + a[5] * b[6],
        a[3] * b[1] + a[4] * b[4] + a[5] * b[7],
        a[3] * b[2] + a[4] * b[5] + a[5] * b[8],
        a[6] * b[0] + a[7] * b[3] + a[8] * b[6],
        a[6] * b[1] + a[7] * b[4] + a[8] * b[7],
        a[6] * b[2] + a[7] * b[5] + a[8] * b[8],
    ]
}
#[inline]
const fn sv3(s: S3, v: V3) -> V3 {
    [
        s[0] * v[0] + s[1] * v[1] + s[2] * v[2],
        s[1] * v[0] + s[3] * v[1] + s[4] * v[2],
        s[2] * v[0] + s[4] * v[1] + s[5] * v[2],
    ]
}
#[inline]
const fn sct3(e: M3, s: S3) -> S3 {
    let (c0, c1, c2) = (
        sv3(s, [e[0], e[3], e[6]]),
        sv3(s, [e[1], e[4], e[7]]),
        sv3(s, [e[2], e[5], e[8]]),
    );
    [
        e[0] * c0[0] + e[3] * c0[1] + e[6] * c0[2],
        e[0] * c1[0] + e[3] * c1[1] + e[6] * c1[2],
        e[0] * c2[0] + e[3] * c2[1] + e[6] * c2[2],
        e[1] * c1[0] + e[4] * c1[1] + e[7] * c1[2],
        e[1] * c2[0] + e[4] * c2[1] + e[7] * c2[2],
        e[2] * c2[0] + e[5] * c2[1] + e[8] * c2[2],
    ]
}
