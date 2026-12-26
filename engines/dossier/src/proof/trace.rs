use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecNeed {
    pub id: String,
    pub statement: String,
    pub section: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckBinding {
    pub check_id: String,
    pub need_id: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeedTrace {
    pub need_id: String,
    pub check_ids: Vec<String>,
    pub all_passed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TraceabilityReport {
    pub total_needs: usize,
    pub covered_needs: usize,
    pub passing_needs: usize,
    pub coverage_pct: f64,
    pub orphaned_needs: Vec<String>,
    pub broken_needs: Vec<String>,
    pub dangling_checks: Vec<String>,
    pub matrix: Vec<NeedTrace>,
    pub passed: bool,
}

fn coverage_pct(covered: usize, total: usize) -> f64 {
    if total == 0 {
        return 100.0;
    }
    let num = f64::from(u32::try_from(covered).unwrap_or(u32::MAX));
    let den = f64::from(u32::try_from(total).unwrap_or(u32::MAX));
    (num / den) * 100.0
}

#[must_use]
pub fn prove_spec_traceability(
    needs: &[SpecNeed],
    verifications: &[CheckBinding],
) -> TraceabilityReport {
    let mut need_index: BTreeMap<&str, &SpecNeed> = BTreeMap::new();
    for need in needs {
        need_index.entry(need.id.as_str()).or_insert(need);
    }

    let mut bindings: BTreeMap<&str, Vec<&CheckBinding>> = BTreeMap::new();
    let mut dangling_checks = Vec::new();
    for check in verifications {
        if need_index.contains_key(check.need_id.as_str()) {
            bindings
                .entry(check.need_id.as_str())
                .or_default()
                .push(check);
        } else {
            dangling_checks.push(check.check_id.clone());
        }
    }
    dangling_checks.sort();

    let mut covered_needs = 0usize;
    let mut passing_needs = 0usize;
    let mut orphaned_needs = Vec::new();
    let mut broken_needs = Vec::new();
    let mut matrix = Vec::with_capacity(need_index.len());

    for &need_id in need_index.keys() {
        let Some(bound) = bindings.get(need_id) else {
            orphaned_needs.push(need_id.to_owned());
            matrix.push(NeedTrace {
                need_id: need_id.to_owned(),
                check_ids: Vec::new(),
                all_passed: false,
            });
            continue;
        };
        covered_needs += 1;
        let mut check_ids: Vec<String> = bound.iter().map(|c| c.check_id.clone()).collect();
        check_ids.sort();
        let all_passed = bound.iter().all(|c| c.passed);
        if all_passed {
            passing_needs += 1;
        } else {
            broken_needs.push(need_id.to_owned());
        }
        matrix.push(NeedTrace {
            need_id: need_id.to_owned(),
            check_ids,
            all_passed,
        });
    }

    let total_needs = need_index.len();
    let coverage_pct = coverage_pct(covered_needs, total_needs);
    let passed = orphaned_needs.is_empty() && broken_needs.is_empty();

    TraceabilityReport {
        total_needs,
        covered_needs,
        passing_needs,
        coverage_pct,
        orphaned_needs,
        broken_needs,
        dangling_checks,
        matrix,
        passed,
    }
}
