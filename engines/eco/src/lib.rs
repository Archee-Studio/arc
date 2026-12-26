use std::collections::BTreeSet;
use std::fmt;

use arc_design::Holds::{One, Plain, Record};
use arc_design::{Answer, Design, Engine, Fault, Finding, Node, Scale, Word, word};
use arc_syntax::Lines as _;
use serde::{Deserialize, Serialize};

const HINT: &str = "eco";

pub const ENGINE: Engine = Engine {
    name: "eco",
    hint: HINT,
    words: WORDS,
    check,
};

macro_rules! enum_str {
    ($name:ident { $($var:ident => $text:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $text)] $var,)+
        }
        impl $name {
            pub const VALUES: &[&str] = &[$($text,)+];
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$var => $text,)+
                }
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

enum_str!(ChangeKind { Form => "form", Fit => "fit", Function => "function", Documentation => "documentation", Supplier => "supplier", Cost => "cost" });
enum_str!(Interchangeability { DropIn => "drop_in", OneWay => "one_way", Breaking => "breaking" });
enum_str!(SignoffRole { Engineering => "engineering", Quality => "quality", Manufacturing => "manufacturing", Procurement => "procurement", Documentation => "documentation" });
enum_str!(SignoffDecision { Approved => "approved", Rejected => "rejected", Pending => "pending" });
enum_str!(EcoClass { Class1Major => "class_1_major", Class2Minor => "class_2_minor", Administrative => "administrative" });
enum_str!(EcoGate { Approved => "approved", PendingSignoff => "pending_signoff", Blocked => "blocked" });

const CHANGE_WORDS: &[Word] = &[
    word("target_path", Plain("text"), "affected path"),
    word("kind", One(ChangeKind::VALUES), "change category"),
    word("summary", Plain("text"), "what changed"),
    word("mass_delta_kg", Plain("number"), "mass delta in kg"),
    word("cost_delta_usd", Plain("number"), "cost delta in USD"),
    word("affected_docs", Plain("number"), "affected docs"),
    word(
        "interchangeability",
        One(Interchangeability::VALUES),
        "compatibility",
    ),
];
const SIGNOFF_WORDS: &[Word] = &[
    word("role", One(SignoffRole::VALUES), "approving role"),
    word("reviewer", Plain("text"), "reviewer id"),
    word("decision", One(SignoffDecision::VALUES), "decision"),
    word("date", Plain("text"), "decision date"),
    word("note", Plain("text"), "signoff note"),
];
const RECORD_WORDS: &[Word] = &[
    word("eco_id", Plain("text"), "ECO identifier"),
    word("from_rev", Plain("text"), "source revision"),
    word("to_rev", Plain("text"), "target revision"),
    word("title", Plain("text"), "ECO title"),
    word("reason", Plain("text"), "justification"),
    word("changes", Record(CHANGE_WORDS), "list of changes"),
    word("approvals", Record(SIGNOFF_WORDS), "list of signoffs"),
];
const WORDS: &[Word] = &[
    word("record", Record(RECORD_WORDS), "ECO record"),
    word("require_approved", Plain("flag"), "require approval"),
    word("max_mass_delta_kg", Plain("number"), "max mass delta kg"),
    word("max_cost_delta_usd", Plain("number"), "max cost delta USD"),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EcoChange {
    pub target_path: String,
    pub kind: ChangeKind,
    pub summary: String,
    pub mass_delta_kg: f64,
    pub cost_delta_usd: f64,
    pub affected_docs: u32,
    pub interchangeability: Interchangeability,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EcoSignoff {
    pub role: SignoffRole,
    pub reviewer: String,
    pub decision: SignoffDecision,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EcoRecord {
    pub eco_id: String,
    pub from_rev: String,
    pub to_rev: String,
    pub title: String,
    pub reason: String,
    pub changes: Vec<EcoChange>,
    #[serde(default)]
    pub approvals: Vec<EcoSignoff>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EcoVerdict {
    pub eco_id: String,
    pub from_rev: String,
    pub to_rev: String,
    pub class: EcoClass,
    pub interchangeability: Interchangeability,
    pub total_mass_delta_kg: f64,
    pub total_cost_delta_usd: f64,
    pub total_affected_docs: u32,
    pub change_count: usize,
    pub required_approvals: Vec<SignoffRole>,
    pub missing_approvals: Vec<SignoffRole>,
    pub rejected_approvals: Vec<SignoffRole>,
    pub blockers: Vec<String>,
    pub gate: EcoGate,
}

struct ChangeRollup {
    class: EcoClass,
    interchangeability: Interchangeability,
    has_commercial: bool,
    mass_delta_kg: f64,
    cost_delta_usd: f64,
    affected_docs: u32,
}

fn count_f64(value: usize) -> f64 {
    let raw = u64::try_from(value).unwrap_or(u64::MAX);
    let hi = u32::try_from(raw >> 32).unwrap_or(u32::MAX);
    let lo = u32::try_from(raw & u64::from(u32::MAX)).unwrap_or(u32::MAX);
    f64::from(hi).mul_add(4_294_967_296.0, f64::from(lo))
}

fn validate_metadata(record: &EcoRecord, blockers: &mut Vec<String>) {
    if record.eco_id.trim().is_empty() {
        blockers.push("eco_id must not be empty".to_owned());
    }
    if record.from_rev.trim().is_empty() || record.to_rev.trim().is_empty() {
        blockers.push("from_rev and to_rev must not be empty".to_owned());
    } else if record.from_rev.trim() == record.to_rev.trim() {
        blockers.push(format!(
            "to_rev `{}` must differ from from_rev",
            record.to_rev.trim()
        ));
    }
    if record.title.trim().is_empty() {
        blockers.push("title must not be empty".to_owned());
    }
    if record.changes.is_empty() {
        blockers.push("ECO must contain at least one change".to_owned());
    }
}

fn classify_changes(changes: &[EcoChange], blockers: &mut Vec<String>) -> ChangeRollup {
    let mut is_major = false;
    let mut is_minor = false;
    let mut has_commercial = false;
    let mut interchangeability = Interchangeability::DropIn;
    let mut mass_delta_kg = 0.0_f64;
    let mut cost_delta_usd = 0.0_f64;
    let mut affected_docs = 0_u32;

    for change in changes {
        if change.target_path.trim().is_empty() {
            blockers.push("change target_path must not be empty".to_owned());
        }
        if change.mass_delta_kg.is_finite() {
            mass_delta_kg += change.mass_delta_kg;
        } else {
            blockers.push(format!(
                "non-finite mass_delta_kg on `{}`",
                change.target_path
            ));
        }
        if change.cost_delta_usd.is_finite() {
            cost_delta_usd += change.cost_delta_usd;
        } else {
            blockers.push(format!(
                "non-finite cost_delta_usd on `{}`",
                change.target_path
            ));
        }
        affected_docs = affected_docs.saturating_add(change.affected_docs);
        interchangeability = interchangeability.max(change.interchangeability);
        match change.kind {
            ChangeKind::Form | ChangeKind::Fit | ChangeKind::Function => is_major = true,
            ChangeKind::Supplier | ChangeKind::Cost => {
                is_minor = true;
                has_commercial = true;
            }
            ChangeKind::Documentation => {}
        }
        is_major |= change.interchangeability == Interchangeability::Breaking;
        is_minor |= change.interchangeability == Interchangeability::OneWay
            || change.mass_delta_kg.abs() > 0.0
            || change.cost_delta_usd.abs() > 0.0;
        has_commercial |= change.cost_delta_usd.abs() > 0.0;
    }

    let class = if is_major {
        EcoClass::Class1Major
    } else if is_minor {
        EcoClass::Class2Minor
    } else {
        EcoClass::Administrative
    };
    ChangeRollup {
        class,
        interchangeability,
        has_commercial,
        mass_delta_kg,
        cost_delta_usd,
        affected_docs,
    }
}

fn required_roles(rollup: &ChangeRollup) -> Vec<SignoffRole> {
    let mut roles = BTreeSet::new();
    match rollup.class {
        EcoClass::Class1Major => {
            roles.extend([
                SignoffRole::Engineering,
                SignoffRole::Quality,
                SignoffRole::Manufacturing,
                SignoffRole::Documentation,
            ]);
            if rollup.has_commercial {
                roles.insert(SignoffRole::Procurement);
            }
        }
        EcoClass::Class2Minor => {
            roles.extend([SignoffRole::Engineering, SignoffRole::Quality]);
            if rollup.has_commercial {
                roles.insert(SignoffRole::Procurement);
            }
            if rollup.affected_docs > 0 {
                roles.insert(SignoffRole::Documentation);
            }
        }
        EcoClass::Administrative => {
            roles.insert(SignoffRole::Documentation);
        }
    }
    roles.into_iter().collect()
}

fn check_signoffs(
    required: &[SignoffRole],
    approvals: &[EcoSignoff],
    blockers: &mut Vec<String>,
) -> (Vec<SignoffRole>, Vec<SignoffRole>) {
    let mut approved = BTreeSet::new();
    let mut rejected = BTreeSet::new();
    for signoff in approvals {
        let reviewer = signoff.reviewer.trim();
        match signoff.decision {
            SignoffDecision::Approved if reviewer.is_empty() => {
                blockers.push(format!(
                    "approval for {} is missing reviewer name",
                    signoff.role
                ));
            }
            SignoffDecision::Approved => {
                approved.insert(signoff.role);
            }
            SignoffDecision::Rejected => {
                rejected.insert(signoff.role);
                let who = if reviewer.is_empty() {
                    "unnamed"
                } else {
                    reviewer
                };
                blockers.push(format!("rejected by {} ({who})", signoff.role));
            }
            SignoffDecision::Pending => {}
        }
    }
    let missing = required
        .iter()
        .copied()
        .filter(|role| !approved.contains(role) || rejected.contains(role))
        .collect();
    (missing, rejected.into_iter().collect())
}

#[must_use]
pub fn evaluate_eco(record: &EcoRecord) -> EcoVerdict {
    let mut blockers = Vec::new();
    validate_metadata(record, &mut blockers);
    let rollup = classify_changes(&record.changes, &mut blockers);
    let required_approvals = required_roles(&rollup);
    let (missing_approvals, rejected_approvals) =
        check_signoffs(&required_approvals, &record.approvals, &mut blockers);

    let gate = if !blockers.is_empty() {
        EcoGate::Blocked
    } else if !missing_approvals.is_empty() {
        EcoGate::PendingSignoff
    } else {
        EcoGate::Approved
    };

    EcoVerdict {
        eco_id: record.eco_id.clone(),
        from_rev: record.from_rev.clone(),
        to_rev: record.to_rev.clone(),
        class: rollup.class,
        interchangeability: rollup.interchangeability,
        total_mass_delta_kg: rollup.mass_delta_kg,
        total_cost_delta_usd: rollup.cost_delta_usd,
        total_affected_docs: rollup.affected_docs,
        change_count: record.changes.len(),
        required_approvals,
        missing_approvals,
        rejected_approvals,
        blockers,
        gate,
    }
}

fn md_cell(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '|' => out.push_str("\\|"),
            '\r' | '\n' => out.push(' '),
            other => out.push(other),
        }
    }
    out
}

fn md_row(out: &mut String, cols: &[&str]) {
    out.add(format_args!("|"));
    for col in cols {
        out.add(format_args!(" {} |", md_cell(col)));
    }
    out.add(format_args!("\n"));
}

#[must_use]
pub fn eco_to_markdown(record: &EcoRecord, verdict: &EcoVerdict) -> String {
    let mut out = String::new();
    let rev = format!("{} -> {}", verdict.from_rev, verdict.to_rev);
    let changes = verdict.change_count.to_string();
    let mass = format!("{:+.4}", verdict.total_mass_delta_kg);
    let cost = format!("{:+.2}", verdict.total_cost_delta_usd);
    let docs = verdict.total_affected_docs.to_string();
    out.line(format_args!(
        "# ECO {}: {}",
        md_cell(&record.eco_id),
        md_cell(&record.title)
    ));
    out.line(format_args!("\n| Field | Value |\n| --- | --- |"));
    for pair in [
        ["Revision", rev.as_str()],
        ["Class", verdict.class.as_str()],
        ["Interchangeability", verdict.interchangeability.as_str()],
        ["Gate", verdict.gate.as_str()],
        ["Reason", record.reason.as_str()],
        ["Changes", changes.as_str()],
        ["Mass delta (kg)", mass.as_str()],
        ["Cost delta (USD)", cost.as_str()],
        ["Affected docs", docs.as_str()],
    ] {
        md_row(&mut out, &pair);
    }
    out.line(format_args!(
        "\n## Changes\n\n| Target | Kind | Summary | Mass delta (kg) | Cost delta (USD) | Docs | Interchangeability |\n| --- | --- | --- | ---: | ---: | ---: | --- |"
    ));
    for change in &record.changes {
        let cm = format!("{:+.4}", change.mass_delta_kg);
        let cc = format!("{:+.2}", change.cost_delta_usd);
        let cd = change.affected_docs.to_string();
        md_row(
            &mut out,
            &[
                &change.target_path,
                change.kind.as_str(),
                &change.summary,
                &cm,
                &cc,
                &cd,
                change.interchangeability.as_str(),
            ],
        );
    }
    out.line(format_args!(
        "\n## Signoffs\n\n| Role | Status | Reviewer | Date | Note |\n| --- | --- | --- | --- | --- |"
    ));
    for role in &verdict.required_approvals {
        match record.approvals.iter().find(|entry| entry.role == *role) {
            Some(e) => md_row(
                &mut out,
                &[
                    role.as_str(),
                    e.decision.as_str(),
                    &e.reviewer,
                    &e.date,
                    &e.note,
                ],
            ),
            None => md_row(&mut out, &[role.as_str(), "missing", "-", "-", "-"]),
        }
    }
    if !verdict.blockers.is_empty() {
        out.line(format_args!("\n## Blockers\n"));
        for blocker in &verdict.blockers {
            out.line(format_args!("- {}", md_cell(blocker)));
        }
    }
    out
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EcoJob {
    record: EcoRecord,
    #[serde(default)]
    require_approved: Option<bool>,
    #[serde(default)]
    max_mass_delta_kg: Option<f64>,
    #[serde(default)]
    max_cost_delta_usd: Option<f64>,
}

fn run(node: &Node, answer: &mut Answer) -> Result<(), Fault> {
    let job: EcoJob = node.record(HINT, Scale::Metres)?;
    let verdict = evaluate_eco(&job.record);
    if job.require_approved.unwrap_or(true) {
        let code = match verdict.gate {
            EcoGate::Approved => 0.0,
            EcoGate::PendingSignoff => 1.0,
            EcoGate::Blocked => 2.0,
        };
        answer.findings.push(
            Finding::most(&node.path, "eco_gate", code, 0.0, "state")
                .say(format!("ECO {} is {}", verdict.eco_id, verdict.gate)),
        );
    }
    let missing_say = if verdict.missing_approvals.is_empty() {
        "all required signoffs complete".to_owned()
    } else {
        let names: Vec<&str> = verdict
            .missing_approvals
            .iter()
            .map(|r| r.as_str())
            .collect();
        format!("missing signoffs: {}", names.join(", "))
    };
    let missing_n = count_f64(verdict.missing_approvals.len());
    answer.findings.push(
        Finding::most(&node.path, "missing_approvals", missing_n, 0.0, "roles").say(missing_say),
    );
    if !verdict.blockers.is_empty() {
        let blockers_n = count_f64(verdict.blockers.len());
        answer.findings.push(
            Finding::most(&node.path, "blockers", blockers_n, 0.0, "issues")
                .say(verdict.blockers.join("; ")),
        );
    }
    for (name, limit, value, unit, say) in [
        (
            "max_mass_delta_kg",
            job.max_mass_delta_kg,
            verdict.total_mass_delta_kg,
            "kg",
            "cumulative ECO mass delta",
        ),
        (
            "max_cost_delta_usd",
            job.max_cost_delta_usd,
            verdict.total_cost_delta_usd,
            "USD",
            "cumulative ECO cost delta",
        ),
    ] {
        if let Some(limit) = limit {
            answer
                .findings
                .push(Finding::most(&node.path, name, value, limit, unit).say(say));
        }
    }
    Ok(())
}

fn check(design: &Design) -> Result<Answer, Fault> {
    let mut answer = Answer::default();
    for node in design.root.walk() {
        if node.hint(HINT, "record").is_some() {
            run(node, &mut answer)?;
        } else if node.fact(HINT).is_some() {
            answer
                .skipped
                .push(format!("{} gives {HINT} no record to evaluate", node.path));
        }
    }
    Ok(answer)
}

#[cfg(test)]
#[path = "eco.test.rs"]
mod tests;
