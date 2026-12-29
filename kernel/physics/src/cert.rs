use arc_units::Dims;

use crate::error::PhysicsError;

pub const CERT_DOMAIN: &[u8] = b"arc.physics.cert.0.1.0";
pub const CERT_SOLUTION_DOMAIN: &[u8] = b"arc.physics.cert.sol.0.1.0";

#[derive(Debug, Clone, PartialEq)]
pub struct VerificationCertificate {
    pub solver_kind: String,
    pub digest: [u8; 32],
    pub residual_norm: f64,
    pub conservation_error: f64,
    pub tolerance: f64,
    pub passed: bool,
    pub dim_tags: Vec<Dims>,
}

impl VerificationCertificate {
    #[must_use]
    pub fn digest_hex(&self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(64);
        for &byte in &self.digest {
            let hi = usize::from(byte >> 4);
            let lo = usize::from(byte & 0x0f);
            if let (Some(&hc), Some(&lc)) = (HEX.get(hi), HEX.get(lo)) {
                out.push(char::from(hc));
                out.push(char::from(lc));
            }
        }
        out
    }
}

fn norm_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

fn seal_inner(
    solver_kind: &str,
    input_bytes: &[u8],
    solution_values: Option<&[f64]>,
    residual_norm: f64,
    conservation_error: f64,
    tolerance: f64,
    dim_tags: &[Dims],
) -> Result<VerificationCertificate, PhysicsError> {
    let domain = if solution_values.is_some() { CERT_SOLUTION_DOMAIN } else { CERT_DOMAIN };
    if !residual_norm.is_finite() || residual_norm < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "residual_norm",
            value: residual_norm,
        });
    }
    if !conservation_error.is_finite() || conservation_error < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "conservation_error",
            value: conservation_error,
        });
    }
    if !tolerance.is_finite() || tolerance <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "tolerance",
            value: tolerance,
        });
    }
    if let Some(vals) = solution_values {
        for &v in vals {
            if !v.is_finite() {
                return Err(PhysicsError::NonFiniteValue { context: "solution_values" });
            }
        }
    }

    let kind_len = u64::try_from(solver_kind.len())
        .map_err(|_err| PhysicsError::InvalidParameter { name: "solver_kind_len", value: 0.0 })?;
    let input_len = u64::try_from(input_bytes.len())
        .map_err(|_err| PhysicsError::InvalidParameter { name: "input_len", value: 0.0 })?;
    let dim_len = u64::try_from(dim_tags.len())
        .map_err(|_err| PhysicsError::InvalidParameter { name: "dim_tags_len", value: 0.0 })?;

    let residual_norm = norm_zero(residual_norm);
    let conservation_error = norm_zero(conservation_error);
    let passed = residual_norm <= tolerance && conservation_error <= tolerance;
    let mut hasher = blake3::Hasher::new();
    let _ = hasher.update(domain);
    let _ = hasher.update(&kind_len.to_le_bytes());
    let _ = hasher.update(solver_kind.as_bytes());
    let _ = hasher.update(&input_len.to_le_bytes());
    let _ = hasher.update(input_bytes);
    let _ = hasher.update(&residual_norm.to_le_bytes());
    let _ = hasher.update(&conservation_error.to_le_bytes());
    let _ = hasher.update(&tolerance.to_le_bytes());
    let _ = hasher.update(&[u8::from(passed)]);
    let _ = hasher.update(&dim_len.to_le_bytes());
    for dim in dim_tags {
        for exp in dim.0 {
            let _ = hasher.update(&exp.to_le_bytes());
        }
    }
    if let Some(vals) = solution_values {
        let sol_len = u64::try_from(vals.len())
            .map_err(|_err| PhysicsError::InvalidParameter { name: "solution_len", value: 0.0 })?;
        let _ = hasher.update(&sol_len.to_le_bytes());
        for &v in vals {
            let _ = hasher.update(&norm_zero(v).to_le_bytes());
        }
    }

    let digest = *hasher.finalize().as_bytes();
    Ok(VerificationCertificate {
        solver_kind: solver_kind.to_owned(),
        digest,
        residual_norm,
        conservation_error,
        tolerance,
        passed,
        dim_tags: dim_tags.to_vec(),
    })
}

pub fn seal_certificate(
    solver_kind: &str,
    input_bytes: &[u8],
    residual_norm: f64,
    conservation_error: f64,
    tolerance: f64,
    dim_tags: &[Dims],
) -> Result<VerificationCertificate, PhysicsError> {
    seal_inner(
        solver_kind,
        input_bytes,
        None,
        residual_norm,
        conservation_error,
        tolerance,
        dim_tags,
    )
}

pub fn seal_certificate_with_solution(
    solver_kind: &str,
    input_bytes: &[u8],
    solution_values: &[f64],
    residual_norm: f64,
    conservation_error: f64,
    tolerance: f64,
    dim_tags: &[Dims],
) -> Result<VerificationCertificate, PhysicsError> {
    seal_inner(
        solver_kind,
        input_bytes,
        Some(solution_values),
        residual_norm,
        conservation_error,
        tolerance,
        dim_tags,
    )
}

#[cfg(test)]
mod tests {
    use arc_units::Dims;

    use super::{seal_certificate, seal_certificate_with_solution};

    fn check(cond: bool, msg: &'static str) -> Result<(), String> {
        if cond { Ok(()) } else { Err(msg.to_owned()) }
    }

    #[test]
    fn solution_binding_changes_digest_and_normalizes_neg_zero() -> Result<(), String> {
        let dims = [Dims::LENGTH];
        let a = seal_certificate_with_solution("k", b"in", &[1.0, 0.0], 1e-12, 0.0, 1e-9, &dims)
            .map_err(|e| e.to_string())?;
        let b = seal_certificate_with_solution("k", b"in", &[1.0, -0.0], 1e-12, 0.0, 1e-9, &dims)
            .map_err(|e| e.to_string())?;
        let c = seal_certificate_with_solution("k", b"in", &[1.0, 2.0], 1e-12, 0.0, 1e-9, &dims)
            .map_err(|e| e.to_string())?;
        let plain = seal_certificate("k", b"in", 1e-12, 0.0, 1e-9, &dims)
            .map_err(|e| e.to_string())?;
        check(a.digest == b.digest, "neg zero normalized")?;
        check(a.digest != c.digest, "solution bound")?;
        check(a.digest != plain.digest, "domain separated")?;
        check(
            seal_certificate_with_solution("k", b"in", &[f64::NAN], 0.0, 0.0, 1e-9, &dims).is_err(),
            "nan rejected",
        )?;
        check(
            seal_certificate_with_solution("k", b"in", &[f64::INFINITY], 0.0, 0.0, 1e-9, &dims)
                .is_err(),
            "inf rejected",
        )
    }
}
