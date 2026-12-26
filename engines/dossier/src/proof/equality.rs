use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct FormulaClaim {
    pub key: String,
    pub claimed: f64,
    pub unit: String,
    pub location: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EqualityMismatch {
    pub key: String,
    pub claimed: f64,
    pub live: Option<f64>,
    pub rel_err: f64,
    pub unit: String,
    pub location: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EqualityReport {
    pub total_claims: usize,
    pub matched: usize,
    pub mismatches: Vec<EqualityMismatch>,
    pub rel_tol: f64,
    pub passed: bool,
}

fn mismatch(
    entry: &FormulaClaim,
    live: Option<f64>,
    rel_err: f64,
    reason: &str,
) -> EqualityMismatch {
    EqualityMismatch {
        key: entry.key.clone(),
        claimed: entry.claimed,
        live,
        rel_err,
        unit: entry.unit.clone(),
        location: entry.location.clone(),
        reason: reason.to_owned(),
    }
}

#[must_use]
pub fn prove_dossier_equality(
    entries: &[FormulaClaim],
    live_values: &BTreeMap<String, f64>,
    rel_tol: f64,
) -> EqualityReport {
    let tol_valid = rel_tol.is_finite() && rel_tol >= 0.0;
    let mut matched = 0usize;
    let mut mismatches = Vec::new();

    for entry in entries {
        if !tol_valid {
            mismatches.push(mismatch(
                entry,
                None,
                f64::INFINITY,
                "invalid relative tolerance",
            ));
            continue;
        }
        if !entry.claimed.is_finite() {
            let live = live_values.get(&entry.key).copied();
            mismatches.push(mismatch(
                entry,
                live,
                f64::INFINITY,
                "non-finite claimed value",
            ));
            continue;
        }
        let Some(&live) = live_values.get(&entry.key) else {
            mismatches.push(mismatch(
                entry,
                None,
                f64::INFINITY,
                "missing live model value",
            ));
            continue;
        };
        if !live.is_finite() {
            mismatches.push(mismatch(
                entry,
                Some(live),
                f64::INFINITY,
                "non-finite live model value",
            ));
            continue;
        }
        let diff = (entry.claimed - live).abs();
        let rel_err = if live.abs() <= 0.0 {
            if diff <= 0.0 { 0.0 } else { f64::INFINITY }
        } else {
            diff / live.abs()
        };
        if rel_err <= rel_tol {
            matched += 1;
        } else {
            mismatches.push(mismatch(
                entry,
                Some(live),
                rel_err,
                "claimed value exceeds relative tolerance",
            ));
        }
    }

    let passed = tol_valid && mismatches.is_empty();
    EqualityReport {
        total_claims: entries.len(),
        matched,
        mismatches,
        rel_tol,
        passed,
    }
}
