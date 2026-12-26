use arc_solid::{Body, Shape, V3};

use crate::skin::{Detail, Skin, skin};
use crate::whole::{Broken, whole};

const MM_TO_M: f64 = 1e-3;
const MM3_TO_M3: f64 = 1e-9;
const MM5_TO_M5: f64 = 1e-15;
const MAX_JACOBI_SWEEPS: usize = 50;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InertiaTensor {
    pub ixx: f64,
    pub iyy: f64,
    pub izz: f64,
    pub ixy: f64,
    pub ixz: f64,
    pub iyz: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MassProps {
    pub volume: f64,
    pub area: f64,
    pub mass: f64,
    pub com: [f64; 3],
    pub inertia_com: InertiaTensor,
    pub principal: [f64; 3],
}

#[derive(Clone, Copy, Debug)]
struct Moments {
    vol6: f64,
    area2: f64,
    mx: f64,
    my: f64,
    mz: f64,
    cxx: f64,
    cyy: f64,
    czz: f64,
    cxy: f64,
    cxz: f64,
    cyz: f64,
}

impl Default for Moments {
    fn default() -> Self {
        Self {
            vol6: 0.0,
            area2: 0.0,
            mx: 0.0,
            my: 0.0,
            mz: 0.0,
            cxx: 0.0,
            cyy: 0.0,
            czz: 0.0,
            cxy: 0.0,
            cxz: 0.0,
            cyz: 0.0,
        }
    }
}

fn dot3([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> f64 {
    ax.mul_add(bx, ay.mul_add(by, az * bz))
}

fn mul_vec(t: &InertiaTensor, [vx, vy, vz]: [f64; 3]) -> [f64; 3] {
    [
        t.ixx.mul_add(vx, t.ixy.mul_add(vy, t.ixz * vz)),
        t.ixy.mul_add(vx, t.iyy.mul_add(vy, t.iyz * vz)),
        t.ixz.mul_add(vx, t.iyz.mul_add(vy, t.izz * vz)),
    ]
}

fn diag_sum(a: f64, b: f64, c: f64) -> f64 {
    a.mul_add(a, b.mul_add(b, c * c)) + a.mul_add(b, b.mul_add(c, c * a))
}

fn cross_sum(au: f64, bu: f64, cu: f64, av: f64, bv: f64, cv: f64) -> f64 {
    let same = 2.0 * au.mul_add(av, bu.mul_add(bv, cu * cv));
    let mixed = au.mul_add(bv, av.mul_add(bu, bu.mul_add(cv, bv * cu))) + cu.mul_add(av, cv * au);
    same + mixed
}

fn givens(app: f64, aqq: f64, apq: f64) -> (f64, f64, f64) {
    let tau = (aqq - app) / (2.0 * apq);
    let denom = tau.abs() + tau.hypot(1.0);
    let t = if tau >= 0.0 {
        1.0 / denom
    } else {
        -1.0 / denom
    };
    let c = 1.0 / t.hypot(1.0);
    let s = t * c;
    (t, c, s)
}

impl InertiaTensor {
    #[must_use]
    pub const fn to_matrix(&self) -> [[f64; 3]; 3] {
        [
            [self.ixx, self.ixy, self.ixz],
            [self.ixy, self.iyy, self.iyz],
            [self.ixz, self.iyz, self.izz],
        ]
    }

    #[must_use]
    pub fn parallel_axis(&self, mass: f64, offset_m: [f64; 3]) -> Self {
        let [dx, dy, dz] = offset_m;
        let dx2 = dx * dx;
        let dy2 = dy * dy;
        let dz2 = dz * dz;
        Self {
            ixx: mass.mul_add(dy2 + dz2, self.ixx),
            iyy: mass.mul_add(dx2 + dz2, self.iyy),
            izz: mass.mul_add(dx2 + dy2, self.izz),
            ixy: (-mass * dx).mul_add(dy, self.ixy),
            ixz: (-mass * dx).mul_add(dz, self.ixz),
            iyz: (-mass * dy).mul_add(dz, self.iyz),
        }
    }

    #[must_use]
    pub fn rotated(&self, r: [[f64; 3]; 3]) -> Self {
        let [r0, r1, r2] = r;
        let ir0 = mul_vec(self, r0);
        let ir1 = mul_vec(self, r1);
        let ir2 = mul_vec(self, r2);
        Self {
            ixx: dot3(r0, ir0),
            iyy: dot3(r1, ir1),
            izz: dot3(r2, ir2),
            ixy: dot3(r0, ir1),
            ixz: dot3(r0, ir2),
            iyz: dot3(r1, ir2),
        }
    }

    #[must_use]
    pub fn trace(&self) -> f64 {
        self.ixx + self.iyy + self.izz
    }

    #[must_use]
    pub fn scaled(&self, factor: f64) -> Self {
        Self {
            ixx: self.ixx * factor,
            iyy: self.iyy * factor,
            izz: self.izz * factor,
            ixy: self.ixy * factor,
            ixz: self.ixz * factor,
            iyz: self.iyz * factor,
        }
    }

    #[must_use]
    pub fn add(&self, other: &Self) -> Self {
        Self {
            ixx: self.ixx + other.ixx,
            iyy: self.iyy + other.iyy,
            izz: self.izz + other.izz,
            ixy: self.ixy + other.ixy,
            ixz: self.ixz + other.ixz,
            iyz: self.iyz + other.iyz,
        }
    }

    #[must_use]
    pub fn principal_moments(&self) -> [f64; 3] {
        let mut t = *self;
        for _ in 0..MAX_JACOBI_SWEEPS {
            let (axy, axz, ayz) = (t.ixy.abs(), t.ixz.abs(), t.iyz.abs());
            let max_off = axy.max(axz).max(ayz);
            let diag = t.ixx.abs() + t.iyy.abs() + t.izz.abs();
            if !max_off.is_finite() || !diag.is_finite() || max_off <= f64::EPSILON * diag {
                break;
            }
            if axy >= axz && axy >= ayz {
                let (k, c, s) = givens(t.ixx, t.iyy, t.ixy);
                let (ixz, iyz) = (t.ixz, t.iyz);
                t.ixx -= k * t.ixy;
                t.iyy += k * t.ixy;
                t.ixy = 0.0;
                t.ixz = c.mul_add(ixz, -(s * iyz));
                t.iyz = s.mul_add(ixz, c * iyz);
            } else if axz >= ayz {
                let (k, c, s) = givens(t.ixx, t.izz, t.ixz);
                let (ixy, iyz) = (t.ixy, t.iyz);
                t.ixx -= k * t.ixz;
                t.izz += k * t.ixz;
                t.ixz = 0.0;
                t.ixy = c.mul_add(ixy, -(s * iyz));
                t.iyz = s.mul_add(ixy, c * iyz);
            } else {
                let (k, c, s) = givens(t.iyy, t.izz, t.iyz);
                let (ixy, ixz) = (t.ixy, t.ixz);
                t.iyy -= k * t.iyz;
                t.izz += k * t.iyz;
                t.iyz = 0.0;
                t.ixy = c.mul_add(ixy, -(s * ixz));
                t.ixz = s.mul_add(ixy, c * ixz);
            }
        }
        let mut out = [t.ixx, t.iyy, t.izz];
        out.sort_by(f64::total_cmp);
        out
    }

    #[must_use]
    pub fn is_physically_valid(&self) -> bool {
        let vals = [self.ixx, self.iyy, self.izz, self.ixy, self.ixz, self.iyz];
        if !vals.iter().all(|v| v.is_finite()) {
            return false;
        }
        let scale = self.ixx.abs().max(self.iyy.abs()).max(self.izz.abs());
        if !(scale > 0.0 && scale.is_finite()) {
            return false;
        }
        let inv = 1.0 / scale;
        let (ixx, iyy, izz) = (self.ixx * inv, self.iyy * inv, self.izz * inv);
        let (ixy, ixz, iyz) = (self.ixy * inv, self.ixz * inv, self.iyz * inv);
        let det2 = ixx.mul_add(iyy, -(ixy * ixy));
        let det3 = ixx * iyy.mul_add(izz, -(iyz * iyz)) - ixy * ixy.mul_add(izz, -(iyz * ixz))
            + ixz * ixy.mul_add(iyz, -(iyy * ixz));
        if !(ixx > 0.0 && det2 > 0.0 && det3 > 0.0) {
            return false;
        }
        let [i1, i2, i3] = self.principal_moments();
        if !(i1 > 0.0 && i2 > 0.0 && i3 > 0.0 && i1.is_finite() && i2.is_finite() && i3.is_finite())
        {
            return false;
        }
        i1 + i2 >= 1e-10f64.mul_add(-i3, i3)
    }
}

impl Moments {
    fn push(&mut self, a: V3, b: V3, c: V3) {
        let det = a.dot(b.cross(c));
        self.vol6 += det;
        self.area2 += (b - a).cross(c - a).size();
        self.mx = det.mul_add(a.x + b.x + c.x, self.mx);
        self.my = det.mul_add(a.y + b.y + c.y, self.my);
        self.mz = det.mul_add(a.z + b.z + c.z, self.mz);
        self.cxx = det.mul_add(diag_sum(a.x, b.x, c.x), self.cxx);
        self.cyy = det.mul_add(diag_sum(a.y, b.y, c.y), self.cyy);
        self.czz = det.mul_add(diag_sum(a.z, b.z, c.z), self.czz);
        self.cxy = det.mul_add(cross_sum(a.x, b.x, c.x, a.y, b.y, c.y), self.cxy);
        self.cxz = det.mul_add(cross_sum(a.x, b.x, c.x, a.z, b.z, c.z), self.cxz);
        self.cyz = det.mul_add(cross_sum(a.y, b.y, c.y, a.z, b.z, c.z), self.cyz);
    }

    fn finish(self, origin: V3, density_kg_m3: f64) -> Option<MassProps> {
        if !(self.vol6.is_finite() && self.vol6 > 0.0 && self.area2.is_finite()) {
            return None;
        }
        let volume = self.vol6 / 6.0;
        let area = self.area2 / 2.0;
        let inv = 1.0 / (4.0 * self.vol6);
        let rel = [self.mx * inv, self.my * inv, self.mz * inv];
        let com = [origin.x + rel[0], origin.y + rel[1], origin.z + rel[2]];
        if !com.iter().all(|v| v.is_finite()) {
            return None;
        }
        let cxx = self.cxx / 60.0;
        let cyy = self.cyy / 60.0;
        let czz = self.czz / 60.0;
        let cxy = self.cxy / 120.0;
        let cxz = self.cxz / 120.0;
        let cyz = self.cyz / 120.0;
        let j_origin = InertiaTensor {
            ixx: cyy + czz,
            iyy: cxx + czz,
            izz: cxx + cyy,
            ixy: -cxy,
            ixz: -cxz,
            iyz: -cyz,
        };
        let inertia_com = j_origin
            .parallel_axis(-volume, rel)
            .scaled(density_kg_m3 * MM5_TO_M5);
        let mass = volume * MM3_TO_M3 * density_kg_m3;
        if !(mass.is_finite() && mass > 0.0) {
            return None;
        }
        let vals = [
            inertia_com.ixx,
            inertia_com.iyy,
            inertia_com.izz,
            inertia_com.ixy,
            inertia_com.ixz,
            inertia_com.iyz,
        ];
        if !vals.iter().all(|v| v.is_finite()) {
            return None;
        }
        let principal = inertia_com.principal_moments();
        Some(MassProps {
            volume,
            area,
            mass,
            com,
            inertia_com,
            principal,
        })
    }
}

impl Skin {
    #[must_use]
    pub fn mass_props(&self, density_kg_m3: f64) -> Option<MassProps> {
        if !(density_kg_m3.is_finite() && density_kg_m3 > 0.0) {
            return None;
        }
        let &[first_idx, _, _] = self.faces.first()?;
        let origin = *self.points.get(first_idx)?;
        if !(origin.x.is_finite() && origin.y.is_finite() && origin.z.is_finite()) {
            return None;
        }
        let mut moments = Moments::default();
        for &[ia, ib, ic] in &self.faces {
            let a = *self.points.get(ia)? - origin;
            let b = *self.points.get(ib)? - origin;
            let c = *self.points.get(ic)? - origin;
            moments.push(a, b, c);
        }
        moments.finish(origin, density_kg_m3)
    }
}

pub fn skin_of(body: &Body) -> Result<Skin, Broken> {
    let span = body.bounds().map_or(1.0, |bounds| bounds.size().size());
    let detail = Detail {
        sag: (span * 1e-4).clamp(1e-4, 0.05),
        fair: true,
    };
    if let [leaf] = body.leaves.as_slice()
        && !leaf.cut
        && leaf.trims.is_empty()
    {
        let max_r = body
            .leaves
            .iter()
            .filter_map(|one| match &one.shape {
                Shape::Turn { outline, .. } => Some(outline.bounds().1.1),
                Shape::Extrude { .. } => None,
            })
            .fold(0.0, f64::max);
        return Ok(skin(leaf, max_r, detail));
    }
    whole(body, detail)
}

#[must_use]
pub fn combine_mass_props(parts: &[MassProps]) -> Option<MassProps> {
    if parts.is_empty() {
        return None;
    }
    let mut volume = 0.0;
    let mut area = 0.0;
    let mut mass = 0.0;
    let mut mx = 0.0;
    let mut my = 0.0;
    let mut mz = 0.0;
    for part in parts {
        let inertia_vals = [
            part.inertia_com.ixx,
            part.inertia_com.iyy,
            part.inertia_com.izz,
            part.inertia_com.ixy,
            part.inertia_com.ixz,
            part.inertia_com.iyz,
        ];
        if !(part.mass.is_finite()
            && part.mass > 0.0
            && part.com.iter().all(|v| v.is_finite())
            && inertia_vals.iter().all(|v| v.is_finite()))
        {
            return None;
        }
        volume += part.volume;
        area += part.area;
        mass += part.mass;
        mx = part.mass.mul_add(part.com[0], mx);
        my = part.mass.mul_add(part.com[1], my);
        mz = part.mass.mul_add(part.com[2], mz);
    }
    if !(mass.is_finite() && mass > 0.0) {
        return None;
    }
    let com = [mx / mass, my / mass, mz / mass];
    if !com.iter().all(|v| v.is_finite()) {
        return None;
    }
    let mut inertia_com = InertiaTensor::default();
    for part in parts {
        let offset_m = [
            (part.com[0] - com[0]) * MM_TO_M,
            (part.com[1] - com[1]) * MM_TO_M,
            (part.com[2] - com[2]) * MM_TO_M,
        ];
        let shifted = part.inertia_com.parallel_axis(part.mass, offset_m);
        inertia_com = inertia_com.add(&shifted);
    }
    let vals = [
        inertia_com.ixx,
        inertia_com.iyy,
        inertia_com.izz,
        inertia_com.ixy,
        inertia_com.ixz,
        inertia_com.iyz,
    ];
    if !vals.iter().all(|v| v.is_finite()) {
        return None;
    }
    let principal = inertia_com.principal_moments();
    Some(MassProps {
        volume,
        area,
        mass,
        com,
        inertia_com,
        principal,
    })
}

#[must_use]
pub fn gravity_torque(
    props: &MassProps,
    pivot_mm: [f64; 3],
    axis_unit: [f64; 3],
    gravity_m_s2: [f64; 3],
) -> f64 {
    let r = [
        (props.com[0] - pivot_mm[0]) * MM_TO_M,
        (props.com[1] - pivot_mm[1]) * MM_TO_M,
        (props.com[2] - pivot_mm[2]) * MM_TO_M,
    ];
    let f = [
        props.mass * gravity_m_s2[0],
        props.mass * gravity_m_s2[1],
        props.mass * gravity_m_s2[2],
    ];
    let tau = [
        r[1].mul_add(f[2], -(r[2] * f[1])),
        r[2].mul_add(f[0], -(r[0] * f[2])),
        r[0].mul_add(f[1], -(r[1] * f[0])),
    ];
    dot3(axis_unit, tau)
}
