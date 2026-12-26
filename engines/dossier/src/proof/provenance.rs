#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FactOrigin {
    Given,
    CatalogSource(String),
    Measured,
    Assumed(String),
    Derived,
    Untagged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactRecord {
    pub key: String,
    pub value: String,
    pub unit: String,
    pub origin: FactOrigin,
    pub section: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProvenanceIssueKind {
    MissingAssumptionReason,
    EmptyCatalogCitation,
    UntaggedMagicConstant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvenanceIssue {
    pub key: String,
    pub kind: ProvenanceIssueKind,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProvenanceLedger {
    pub total_facts: usize,
    pub tagged_facts: usize,
    pub given_count: usize,
    pub catalog_count: usize,
    pub measured_count: usize,
    pub assumed_count: usize,
    pub derived_count: usize,
    pub untagged_count: usize,
    pub provenance_coverage_pct: f64,
    pub issues: Vec<ProvenanceIssue>,
    pub entries: Vec<FactRecord>,
    pub passed: bool,
}

fn coverage_pct(tagged: usize, total: usize) -> f64 {
    if total == 0 {
        return 100.0;
    }
    let num = f64::from(u32::try_from(tagged).unwrap_or(u32::MAX));
    let den = f64::from(u32::try_from(total).unwrap_or(u32::MAX));
    (num / den) * 100.0
}

#[must_use]
pub fn build_provenance_ledger(facts: &[FactRecord]) -> ProvenanceLedger {
    let mut entries = facts.to_vec();
    entries.sort_by(|a, b| a.section.cmp(&b.section).then_with(|| a.key.cmp(&b.key)));

    let mut tagged_facts = 0usize;
    let mut given_count = 0usize;
    let mut catalog_count = 0usize;
    let mut measured_count = 0usize;
    let mut assumed_count = 0usize;
    let mut derived_count = 0usize;
    let mut untagged_count = 0usize;
    let mut issues = Vec::new();

    for fact in &entries {
        match &fact.origin {
            FactOrigin::Given => {
                given_count += 1;
                tagged_facts += 1;
            }
            FactOrigin::CatalogSource(source) => {
                catalog_count += 1;
                if source.trim().is_empty() {
                    issues.push(ProvenanceIssue {
                        key: fact.key.clone(),
                        kind: ProvenanceIssueKind::EmptyCatalogCitation,
                        detail: "catalog source citation is empty".to_owned(),
                    });
                } else {
                    tagged_facts += 1;
                }
            }
            FactOrigin::Measured => {
                measured_count += 1;
                tagged_facts += 1;
            }
            FactOrigin::Assumed(reason) => {
                assumed_count += 1;
                if reason.trim().is_empty() {
                    issues.push(ProvenanceIssue {
                        key: fact.key.clone(),
                        kind: ProvenanceIssueKind::MissingAssumptionReason,
                        detail: "assumption is missing a rationale".to_owned(),
                    });
                } else {
                    tagged_facts += 1;
                }
            }
            FactOrigin::Derived => {
                derived_count += 1;
                tagged_facts += 1;
            }
            FactOrigin::Untagged => {
                untagged_count += 1;
                issues.push(ProvenanceIssue {
                    key: fact.key.clone(),
                    kind: ProvenanceIssueKind::UntaggedMagicConstant,
                    detail: "parameter has no provenance tag".to_owned(),
                });
            }
        }
    }

    let total_facts = entries.len();
    let provenance_coverage_pct = coverage_pct(tagged_facts, total_facts);
    let passed = issues.is_empty();

    ProvenanceLedger {
        total_facts,
        tagged_facts,
        given_count,
        catalog_count,
        measured_count,
        assumed_count,
        derived_count,
        untagged_count,
        provenance_coverage_pct,
        issues,
        entries,
        passed,
    }
}
