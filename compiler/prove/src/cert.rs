use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

pub const SCHEMA_VERSION: &str = "1.0.0";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClashEntry {
    pub a: String,
    pub b: String,
    pub at: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escape: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProofSummary {
    pub path: String,
    pub check: String,
    pub method: String,
    pub status: String,
    pub boxes_checked: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_margin: Option<f64>,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct M6Summary {
    pub clean: bool,
    pub total: usize,
    pub balloon_overlaps: usize,
    pub text_overlaps: usize,
    pub frame_touches: usize,
    pub duplicate_overprints: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarginEntry {
    pub rank: usize,
    pub path: String,
    pub detail: String,
    pub margin_pct: f64,
    pub delta: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VerificationCertificate {
    pub schema_version: String,
    pub model_sha256: String,
    pub passed: bool,
    pub checks_total: usize,
    pub checks_passed: usize,
    pub clashes: Vec<ClashEntry>,
    pub interval_proofs: Vec<ProofSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub m6_audit: Option<M6Summary>,
    pub headroom_top: Vec<MarginEntry>,
    pub certificate_sha256: String,
}

#[derive(Serialize)]
struct CertificatePayload<'a> {
    schema_version: &'a str,
    model_sha256: &'a str,
    passed: bool,
    checks_total: usize,
    checks_passed: usize,
    clashes: &'a [ClashEntry],
    interval_proofs: &'a [ProofSummary],
    m6_audit: Option<&'a M6Summary>,
    headroom_top: &'a [MarginEntry],
}

fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        let hi = usize::from(byte >> 4);
        let lo = usize::from(byte & 0x0f);
        if let Some(&ch) = DIGITS.get(hi) {
            out.push(char::from(ch));
        }
        if let Some(&ch) = DIGITS.get(lo) {
            out.push(char::from(ch));
        }
    }
    out
}

#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex_lower(&hasher.finalize())
}

fn payload_hash(payload: &CertificatePayload<'_>) -> String {
    let bytes = serde_json::to_vec(payload).unwrap_or_default();
    sha256_hex(&bytes)
}

#[derive(Clone, Debug)]
pub struct CertificateInput {
    pub model_sha256: String,
    pub passed: bool,
    pub checks_total: usize,
    pub checks_passed: usize,
    pub clashes: Vec<ClashEntry>,
    pub interval_proofs: Vec<ProofSummary>,
    pub m6_audit: Option<M6Summary>,
    pub headroom_top: Vec<MarginEntry>,
}

#[must_use]
pub fn build_certificate(input: CertificateInput) -> VerificationCertificate {
    let payload = CertificatePayload {
        schema_version: SCHEMA_VERSION,
        model_sha256: &input.model_sha256,
        passed: input.passed,
        checks_total: input.checks_total,
        checks_passed: input.checks_passed,
        clashes: &input.clashes,
        interval_proofs: &input.interval_proofs,
        m6_audit: input.m6_audit.as_ref(),
        headroom_top: &input.headroom_top,
    };
    let certificate_sha256 = payload_hash(&payload);
    VerificationCertificate {
        schema_version: SCHEMA_VERSION.to_owned(),
        model_sha256: input.model_sha256,
        passed: input.passed,
        checks_total: input.checks_total,
        checks_passed: input.checks_passed,
        clashes: input.clashes,
        interval_proofs: input.interval_proofs,
        m6_audit: input.m6_audit,
        headroom_top: input.headroom_top,
        certificate_sha256,
    }
}

#[must_use]
pub fn verify_certificate_hash(cert: &VerificationCertificate) -> bool {
    let payload = CertificatePayload {
        schema_version: &cert.schema_version,
        model_sha256: &cert.model_sha256,
        passed: cert.passed,
        checks_total: cert.checks_total,
        checks_passed: cert.checks_passed,
        clashes: &cert.clashes,
        interval_proofs: &cert.interval_proofs,
        m6_audit: cert.m6_audit.as_ref(),
        headroom_top: &cert.headroom_top,
    };
    payload_hash(&payload) == cert.certificate_sha256
}

pub fn write_certificate(path: &Path, cert: &VerificationCertificate) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create certificate directory: {err}\n"))?;
    }
    let json = serde_json::to_string_pretty(cert)
        .map_err(|err| format!("failed to serialize certificate: {err}\n"))?;
    std::fs::write(path, format!("{json}\n"))
        .map_err(|err| format!("failed to write certificate {}: {err}\n", path.display()))
}
