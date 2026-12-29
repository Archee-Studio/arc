use arc_geom::{Transform3, Vec3};
use arc_sys_fs::{Fs, normalize_path};

use crate::emit_mjcf::emit_mjcf;
use crate::emit_sdf::emit_sdf;
use crate::emit_urdf::emit_urdf;
use crate::error::RoboticsError;
use crate::model::RobotModel;

pub const URDF_DIGEST_DOMAIN: &[u8] = b"arc.robotics.urdf.0.1.0";
pub const SDF_DIGEST_DOMAIN: &[u8] = b"arc.robotics.sdf.0.1.0";
pub const MJCF_DIGEST_DOMAIN: &[u8] = b"arc.robotics.mjcf.0.1.0";
pub const BUNDLE_DIGEST_DOMAIN: &[u8] = b"arc.robotics.bundle.0.1.0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RobotBundle {
    pub urdf_path: String,
    pub sdf_path: String,
    pub mjcf_path: String,
    pub urdf_digest: [u8; 32],
    pub sdf_digest: [u8; 32],
    pub mjcf_digest: [u8; 32],
    pub bundle_digest: [u8; 32],
}

#[must_use]
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

pub(crate) fn fmt_f64(v: f64) -> String {
    let clean = if v == 0.0 || v.abs() < 1e-12 { 0.0 } else { v };
    let mut s = format!("{clean:.9}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.push('0');
        }
    }
    if s == "-0.0" {
        return String::from("0.0");
    }
    s
}

pub(crate) fn fmt_vec3(v: Vec3) -> String {
    format!("{} {} {}", fmt_f64(v.x), fmt_f64(v.y), fmt_f64(v.z))
}

#[must_use]
pub fn rotation_to_rpy(tf: &Transform3) -> (f64, f64, f64) {
    let [r0, r1, r2] = tf.rotation_rows();
    let sin_p = (-r2.x).clamp(-1.0, 1.0);
    let pitch = sin_p.asin();
    if (1.0 - sin_p.abs()) <= 1e-12 {
        let roll = (-r1.z).atan2(r1.y);
        (roll, pitch, 0.0)
    } else {
        let roll = r2.y.atan2(r2.z);
        let yaw = r1.x.atan2(r0.x);
        (roll, pitch, yaw)
    }
}

#[must_use]
pub fn rotation_to_quat(tf: &Transform3) -> [f64; 4] {
    let [r0, r1, r2] = tf.rotation_rows();
    let trace = r0.x + r1.y + r2.z;
    let [w, x, y, z] = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [0.25 * s, (r2.y - r1.z) / s, (r0.z - r2.x) / s, (r1.x - r0.y) / s]
    } else if r0.x > r1.y && r0.x > r2.z {
        let s = (1.0 + r0.x - r1.y - r2.z).sqrt() * 2.0;
        [(r2.y - r1.z) / s, 0.25 * s, (r0.y + r1.x) / s, (r0.z + r2.x) / s]
    } else if r1.y > r2.z {
        let s = (1.0 + r1.y - r0.x - r2.z).sqrt() * 2.0;
        [(r0.z - r2.x) / s, (r0.y + r1.x) / s, 0.25 * s, (r1.z + r2.y) / s]
    } else {
        let s = (1.0 + r2.z - r0.x - r1.y).sqrt() * 2.0;
        [(r1.x - r0.y) / s, (r0.z + r2.x) / s, (r1.z + r2.y) / s, 0.25 * s]
    };
    let len = (w * w + x * x + y * y + z * z).sqrt();
    let inv = if len > 0.0 { 1.0 / len } else { 1.0 };
    let sign = if w < 0.0 { -1.0 } else { 1.0 };
    [w * inv * sign, x * inv * sign, y * inv * sign, z * inv * sign]
}

pub(crate) fn fmt_quat(tf: &Transform3) -> String {
    let [qw, qx, qy, qz] = rotation_to_quat(tf);
    format!(
        "{} {} {} {}",
        fmt_f64(qw),
        fmt_f64(qx),
        fmt_f64(qy),
        fmt_f64(qz)
    )
}

pub(crate) fn fmt_pose_rpy(tf: &Transform3) -> String {
    let (r, p, y) = rotation_to_rpy(tf);
    format!(
        "{} {} {} {}",
        fmt_vec3(tf.translation()),
        fmt_f64(r),
        fmt_f64(p),
        fmt_f64(y)
    )
}

pub(crate) fn push_line(out: &mut String, line: &str) {
    out.push_str(line);
    out.push('\n');
}

fn domain_digest(domain: &[u8], bytes: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain);
    hasher.update(bytes);
    *hasher.finalize().as_bytes()
}

#[must_use]
pub fn digest_robot_bundle(
    model_name: &str,
    urdf_digest: &[u8; 32],
    sdf_digest: &[u8; 32],
    mjcf_digest: &[u8; 32],
) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(BUNDLE_DIGEST_DOMAIN);
    hasher.update(model_name.as_bytes());
    hasher.update(urdf_digest);
    hasher.update(sdf_digest);
    hasher.update(mjcf_digest);
    *hasher.finalize().as_bytes()
}

pub fn write_robot_bundle<F: Fs>(
    fs: &mut F,
    dir: &str,
    model: &RobotModel,
) -> Result<RobotBundle, RoboticsError> {
    let urdf = emit_urdf(model)?;
    let sdf = emit_sdf(model)?;
    let mjcf = emit_mjcf(model)?;
    let base_dir = normalize_path(dir)?;
    let join = |ext: &str| {
        if base_dir.is_empty() {
            format!("{}.{ext}", model.name)
        } else {
            format!("{base_dir}/{}.{ext}", model.name)
        }
    };
    let urdf_path = normalize_path(&join("urdf"))?;
    let sdf_path = normalize_path(&join("sdf"))?;
    let mjcf_path = normalize_path(&join("xml"))?;
    fs.write_atomic(&urdf_path, urdf.as_bytes())?;
    fs.write_atomic(&sdf_path, sdf.as_bytes())?;
    fs.write_atomic(&mjcf_path, mjcf.as_bytes())?;
    let urdf_digest = domain_digest(URDF_DIGEST_DOMAIN, urdf.as_bytes());
    let sdf_digest = domain_digest(SDF_DIGEST_DOMAIN, sdf.as_bytes());
    let mjcf_digest = domain_digest(MJCF_DIGEST_DOMAIN, mjcf.as_bytes());
    let bundle_digest = digest_robot_bundle(&model.name, &urdf_digest, &sdf_digest, &mjcf_digest);
    Ok(RobotBundle {
        urdf_path,
        sdf_path,
        mjcf_path,
        urdf_digest,
        sdf_digest,
        mjcf_digest,
        bundle_digest,
    })
}
