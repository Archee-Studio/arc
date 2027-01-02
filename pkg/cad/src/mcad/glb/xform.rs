use arc_kernel::geom::Vec3;

use crate::mcad::error::GltfError;
use crate::mcad::num::f64_to_f32_finite;

pub(crate) const IDENTITY_MAT4: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

pub(crate) fn compose_trs(t: [f64; 3], r: [f64; 4], s: [f64; 3]) -> [f64; 16] {
    let (x, y, z, w) = (r[0], r[1], r[2], r[3]);
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, xy, xz) = (x * x2, x * y2, x * z2);
    let (yy, yz, zz) = (y * y2, y * z2, z * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    [
        (1.0 - (yy + zz)) * s[0],
        (xy + wz) * s[0],
        (xz - wy) * s[0],
        0.0,
        (xy - wz) * s[1],
        (1.0 - (xx + zz)) * s[1],
        (yz + wx) * s[1],
        0.0,
        (xz + wy) * s[2],
        (yz - wx) * s[2],
        (1.0 - (xx + yy)) * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

pub(crate) fn mul_mat4(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut out = [0.0_f64; 16];
    for col in 0..4 {
        for row in 0..4 {
            let mut sum = 0.0_f64;
            for k in 0..4 {
                if let (Some(&av), Some(&bv)) = (a.get(k * 4 + row), b.get(col * 4 + k)) {
                    sum += av * bv;
                }
            }
            if let Some(dst) = out.get_mut(col * 4 + row) {
                *dst = sum;
            }
        }
    }
    out
}

pub(crate) fn mul_mat4_point(m: &[f64; 16], p: [f64; 3]) -> [f64; 3] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

pub(crate) fn det3(m: &[f64; 16]) -> f64 {
    m[0] * (m[5] * m[10] - m[9] * m[6])
        - m[4] * (m[1] * m[10] - m[9] * m[2])
        + m[8] * (m[1] * m[6] - m[5] * m[2])
}

pub(crate) fn normal_matrix(m: &[f64; 16], det: f64) -> [[f64; 3]; 3] {
    let s = if det < 0.0 { -1.0 } else { 1.0 };
    [
        [
            s * (m[5] * m[10] - m[9] * m[6]),
            s * (m[9] * m[2] - m[1] * m[10]),
            s * (m[1] * m[6] - m[5] * m[2]),
        ],
        [
            s * (m[8] * m[6] - m[4] * m[10]),
            s * (m[0] * m[10] - m[8] * m[2]),
            s * (m[4] * m[2] - m[0] * m[6]),
        ],
        [
            s * (m[4] * m[9] - m[8] * m[5]),
            s * (m[8] * m[1] - m[0] * m[9]),
            s * (m[0] * m[5] - m[4] * m[1]),
        ],
    ]
}

pub(crate) fn mul_mat3(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2],
        m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2],
        m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2],
    ]
}

pub(crate) fn yup_to_zup(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], -p[2], p[1])
}

pub(crate) fn normalize_f32_vec3(v: Vec3) -> [f32; 3] {
    let len = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
    if len > 1e-30 && len.is_finite() {
        let nx = f64_to_f32_finite(v.x / len).unwrap_or(0.0);
        let ny = f64_to_f32_finite(v.y / len).unwrap_or(0.0);
        let nz = f64_to_f32_finite(v.z / len).unwrap_or(0.0);
        if nx * nx + ny * ny + nz * nz > 1e-6 {
            return [nx, ny, nz];
        }
    }
    [0.0, 0.0, 1.0]
}

pub(crate) fn assemble_triangles(
    mode: u32,
    indices: &[u32],
    pos_count: usize,
) -> Result<Vec<[u32; 3]>, GltfError> {
    let check = |i: u32| -> Result<(), GltfError> {
        let iu = usize::try_from(i)
            .ok()
            .ok_or(GltfError::IntegerOverflow { field: "gltf index" })?;
        if iu >= pos_count {
            return Err(GltfError::IndexOutOfBounds {
                index: i,
                vertex_count: pos_count,
            });
        }
        Ok(())
    };
    let mut tris = Vec::new();
    match mode {
        4 => {
            tris.reserve(indices.len() / 3);
            for tri in indices.as_chunks::<3>().0 {
                check(tri[0])?;
                check(tri[1])?;
                check(tri[2])?;
                tris.push(*tri);
            }
        }
        5 => {
            if indices.len() >= 3 {
                for i in 0..indices.len() - 2 {
                    let (Some(&a), Some(&b), Some(&c)) =
                        (indices.get(i), indices.get(i + 1), indices.get(i + 2))
                    else {
                        break;
                    };
                    check(a)?;
                    check(b)?;
                    check(c)?;
                    if a == b || b == c || c == a {
                        continue;
                    }
                    if i.is_multiple_of(2) {
                        tris.push([a, b, c]);
                    } else {
                        tris.push([b, a, c]);
                    }
                }
            }
        }
        6 => {
            if indices.len() >= 3 {
                let first = indices.first().copied().unwrap_or(0);
                check(first)?;
                for i in 1..indices.len() - 1 {
                    let (Some(&b), Some(&c)) = (indices.get(i), indices.get(i + 1)) else {
                        break;
                    };
                    check(b)?;
                    check(c)?;
                    if first == b || b == c || c == first {
                        continue;
                    }
                    tris.push([first, b, c]);
                }
            }
        }
        0..=3 => {}
        other => {
            return Err(GltfError::Format(format!(
                "unsupported gltf primitive mode {other}"
            )));
        }
    }
    Ok(tris)
}
