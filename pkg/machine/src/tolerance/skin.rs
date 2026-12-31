use arc_kernel::geom::{Transform3, Vec3};

use super::Sdt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinSample {
    pub index: usize,
    pub sdt: Sdt,
    pub pose: Transform3,
    pub a2_mm: f64,
    pub a3_mm: f64,
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn unit_signed(state: &mut u64) -> f64 {
    let bits = u32::try_from(splitmix64(state) >> 40).unwrap_or(0);
    let u = f64::from(bits) * (1.0 / 16_777_216.0);
    u * 2.0 - 1.0
}

fn sdt_to_pose_m(s: Sdt) -> Transform3 {
    let t = Vec3::new(s.tx * 1e-3, s.ty * 1e-3, s.tz * 1e-3);
    let angle = s.rot_norm();
    if angle <= 1e-12 {
        return Transform3::from_translation(t).unwrap_or(Transform3::IDENTITY);
    }
    let axis = Vec3::new(s.rx / angle, s.ry / angle, s.rz / angle);
    Transform3::from_axis_angle(axis, angle, t).unwrap_or(Transform3::IDENTITY)
}

#[must_use]
pub fn sample_skin_model(bound: Sdt, form_amp_mm: f64, count: usize, seed: u64) -> Vec<SkinSample> {
    let mut state = seed ^ 0xA5A5_5A5A_1234_5678;
    let corners: [[f64; 6]; 8] = [
        [1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        [-1.0, 1.0, -1.0, -1.0, 1.0, -1.0],
        [1.0, -1.0, -1.0, 1.0, -1.0, -1.0],
        [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0],
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0, -1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0, 0.0, -1.0, 0.0],
    ];
    let amp = form_amp_mm.max(0.0);
    let mut out = Vec::with_capacity(count);
    for idx in 0..count {
        let coeffs = if let Some(&c) = corners.get(idx) {
            c
        } else {
            [
                unit_signed(&mut state),
                unit_signed(&mut state),
                unit_signed(&mut state),
                unit_signed(&mut state),
                unit_signed(&mut state),
                unit_signed(&mut state),
            ]
        };
        let sdt = Sdt {
            rx: bound.rx * coeffs[0],
            ry: bound.ry * coeffs[1],
            rz: bound.rz * coeffs[2],
            tx: bound.tx * coeffs[3],
            ty: bound.ty * coeffs[4],
            tz: bound.tz * coeffs[5],
        };
        let w2 = unit_signed(&mut state);
        let w3 = unit_signed(&mut state);
        let norm = (w2.abs() + w3.abs()).max(1.0);
        let a2_mm = amp * w2 / norm;
        let a3_mm = amp * w3 / norm;
        out.push(SkinSample {
            index: idx,
            sdt,
            pose: sdt_to_pose_m(sdt),
            a2_mm,
            a3_mm,
        });
    }
    out
}

#[must_use]
pub fn skin_radial_error(sample: &SkinSample, theta_rad: f64) -> f64 {
    sample.a2_mm * (2.0 * theta_rad).cos() + sample.a3_mm * (3.0 * theta_rad).cos()
}

#[must_use]
pub fn worst_skin_clearance_mm(
    nominal_mm: f64,
    bound: Sdt,
    form_amp_mm: f64,
    count: usize,
    seed: u64,
) -> f64 {
    let samples = sample_skin_model(bound, form_amp_mm, count, seed);
    let mut worst = nominal_mm;
    for s in samples {
        let form = s.a2_mm.abs() + s.a3_mm.abs();
        let shift = s.sdt.trans_norm() + form;
        worst = worst.min(nominal_mm - shift);
    }
    worst
}
