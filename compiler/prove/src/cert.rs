use crate::error::ProveError;
use crate::expr::ProofExpr;
use crate::interval::Interval;
use crate::prover::ProofOutcome;

pub const CERT_SCHEMA_VERSION: &str = "0.1.0";
const CERT_DOMAIN: &str = "arc.prove.cert.0.1.0";
const EXPR_DOMAIN: &str = "arc.prove.expr.0.1.0";
const BOUNDS_DOMAIN: &str = "arc.prove.bounds.0.1.0";

const OUTCOME_PROVED: u8 = 0;
const OUTCOME_COUNTEREXAMPLE: u8 = 1;
const OUTCOME_UNKNOWN: u8 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerificationCertificate {
    pub schema_version: String,
    pub obligation_name: String,
    pub world_digest: [u8; 32],
    pub expr_digest: [u8; 32],
    pub bounds_digest: [u8; 32],
    pub outcome_tag: u8,
    pub detail_digest: [u8; 32],
    pub cert_digest: [u8; 32],
}

fn len_le(len: usize) -> [u8; 8] {
    u64::try_from(len).unwrap_or(u64::MAX).to_le_bytes()
}

fn hash_str_framed(hasher: &mut blake3::Hasher, tag: u8, value: &str) {
    hasher.update(&[tag]);
    hasher.update(&len_le(value.len()));
    hasher.update(value.as_bytes());
}

fn hex_of(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        if let (Some(&hi), Some(&lo)) = (HEX.get(usize::from(b >> 4)), HEX.get(usize::from(b & 0x0f)))
        {
            out.push(char::from(hi));
            out.push(char::from(lo));
        }
    }
    out
}

pub fn hash_expr(expr: &ProofExpr) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hash_str_framed(&mut hasher, 1, EXPR_DOMAIN);
    let bytes = expr.canonical_bytes();
    hasher.update(&[2]);
    hasher.update(&len_le(bytes.len()));
    hasher.update(&bytes);
    *hasher.finalize().as_bytes()
}

pub fn hash_bounds(bounds: &[Interval]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hash_str_framed(&mut hasher, 1, BOUNDS_DOMAIN);
    hasher.update(&[2]);
    hasher.update(&len_le(bounds.len()));
    for iv in bounds {
        let lo = if iv.lo() == 0.0 { 0.0 } else { iv.lo() };
        let hi = if iv.hi() == 0.0 { 0.0 } else { iv.hi() };
        hasher.update(&lo.to_bits().to_le_bytes());
        hasher.update(&hi.to_bits().to_le_bytes());
    }
    *hasher.finalize().as_bytes()
}

fn outcome_tag_and_detail(outcome: &ProofOutcome) -> (u8, [u8; 32]) {
    let mut hasher = blake3::Hasher::new();
    match outcome {
        ProofOutcome::Proved => {
            hasher.update(&[OUTCOME_PROVED]);
            (OUTCOME_PROVED, *hasher.finalize().as_bytes())
        }
        ProofOutcome::Counterexample(point) => {
            hasher.update(&[OUTCOME_COUNTEREXAMPLE]);
            hasher.update(&len_le(point.len()));
            for &coord in point {
                let c = if coord == 0.0 { 0.0 } else { coord };
                hasher.update(&c.to_bits().to_le_bytes());
            }
            (OUTCOME_COUNTEREXAMPLE, *hasher.finalize().as_bytes())
        }
        ProofOutcome::Unknown(reason) => {
            hasher.update(&[OUTCOME_UNKNOWN]);
            let text = format!("{reason:?}");
            hash_str_framed(&mut hasher, 3, &text);
            (OUTCOME_UNKNOWN, *hasher.finalize().as_bytes())
        }
    }
}

fn compute_cert_digest(
    schema_version: &str,
    obligation_name: &str,
    world_digest: &[u8; 32],
    expr_digest: &[u8; 32],
    bounds_digest: &[u8; 32],
    outcome_tag: u8,
    detail_digest: &[u8; 32],
) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hash_str_framed(&mut hasher, 1, CERT_DOMAIN);
    hash_str_framed(&mut hasher, 2, schema_version);
    hash_str_framed(&mut hasher, 3, obligation_name);
    hasher.update(&[4]);
    hasher.update(world_digest);
    hasher.update(&[5]);
    hasher.update(expr_digest);
    hasher.update(&[6]);
    hasher.update(bounds_digest);
    hasher.update(&[7, outcome_tag]);
    hasher.update(&[8]);
    hasher.update(detail_digest);
    *hasher.finalize().as_bytes()
}

pub fn issue_certificate(
    obligation_name: &str,
    world_digest: [u8; 32],
    expr: &ProofExpr,
    bounds: &[Interval],
    outcome: &ProofOutcome,
) -> VerificationCertificate {
    let expr_digest = hash_expr(expr);
    let bounds_digest = hash_bounds(bounds);
    let (outcome_tag, detail_digest) = outcome_tag_and_detail(outcome);
    let cert_digest = compute_cert_digest(
        CERT_SCHEMA_VERSION,
        obligation_name,
        &world_digest,
        &expr_digest,
        &bounds_digest,
        outcome_tag,
        &detail_digest,
    );
    VerificationCertificate {
        schema_version: CERT_SCHEMA_VERSION.to_owned(),
        obligation_name: obligation_name.to_owned(),
        world_digest,
        expr_digest,
        bounds_digest,
        outcome_tag,
        detail_digest,
        cert_digest,
    }
}

pub fn verify_certificate(
    cert: &VerificationCertificate,
    expected_world_digest: [u8; 32],
    expr: &ProofExpr,
    bounds: &[Interval],
) -> Result<(), ProveError> {
    if cert.schema_version != CERT_SCHEMA_VERSION {
        return Err(ProveError::SchemaMismatch {
            expected: CERT_SCHEMA_VERSION.to_owned(),
            actual: cert.schema_version.clone(),
        });
    }
    if cert.world_digest != expected_world_digest {
        return Err(ProveError::WorldDigestMismatch);
    }
    let expr_digest = hash_expr(expr);
    let bounds_digest = hash_bounds(bounds);
    if cert.expr_digest != expr_digest || cert.bounds_digest != bounds_digest {
        return Err(ProveError::ObligationMismatch);
    }
    let recomputed = compute_cert_digest(
        &cert.schema_version,
        &cert.obligation_name,
        &cert.world_digest,
        &cert.expr_digest,
        &cert.bounds_digest,
        cert.outcome_tag,
        &cert.detail_digest,
    );
    if cert.cert_digest != recomputed {
        return Err(ProveError::CertificateMismatch {
            expected: hex_of(&recomputed),
            actual: hex_of(&cert.cert_digest),
        });
    }
    Ok(())
}
