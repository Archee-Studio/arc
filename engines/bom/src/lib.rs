use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use arc_design::Holds::{One, Plain, Record};
use arc_design::{Answer, Design, Engine, Fault, Finding, Node, Scale, Word, word};
use arc_syntax::Lines as _;
use serde::{Deserialize, Serialize};
use thiserror::Error;

const HINT: &str = "bom";

pub const ENGINE: Engine = Engine {
    name: "bom",
    hint: HINT,
    words: WORDS,
    check,
};

const SUPPLY_VALUES: &[&str] = &["make", "buy", "stock"];

const ITEM_WORDS: &[Word] = &[
    word("part_code", Plain("text"), "unique part identifier"),
    word("revision", Plain("text"), "part revision label"),
    word("description", Plain("text"), "short part description"),
    word("quantity", Plain("number"), "units required per parent"),
    word("unit_mass_kg", Plain("number"), "mass per unit in kg"),
    word("unit_cost_usd", Plain("number"), "cost per unit in USD"),
    word("lead_time_days", Plain("number"), "lead time in days"),
    word("supply", One(SUPPLY_VALUES), "make, buy or stock"),
    word(
        "supplier_count",
        Plain("number"),
        "qualified supplier count",
    ),
    word("material", Plain("text"), "material specification"),
    word("children", Plain("list"), "child assembly items"),
];

const WORDS: &[Word] = &[
    word("items", Record(ITEM_WORDS), "top-level BOM items"),
    word(
        "mass_budget_kg",
        Plain("number"),
        "maximum total mass in kg",
    ),
    word(
        "cost_budget_usd",
        Plain("number"),
        "maximum total cost in USD",
    ),
    word(
        "max_lead_time_days",
        Plain("number"),
        "maximum critical-path lead time in days",
    ),
    word(
        "allow_single_source",
        Plain("flag"),
        "whether single-source bought parts pass policy",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupplyKind {
    Make,
    Buy,
    Stock,
}

impl SupplyKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Make => "make",
            Self::Buy => "buy",
            Self::Stock => "stock",
        }
    }
}

impl fmt::Display for SupplyKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BomItem {
    pub part_code: String,
    pub revision: String,
    pub description: String,
    pub quantity: u64,
    pub unit_mass_kg: f64,
    pub unit_cost_usd: f64,
    pub lead_time_days: u32,
    pub supply: SupplyKind,
    pub supplier_count: u32,
    pub material: String,
    #[serde(default)]
    pub children: Vec<Self>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BomLine {
    pub part_code: String,
    pub revision: String,
    pub description: String,
    pub total_quantity: u64,
    pub unit_mass_kg: f64,
    pub extended_mass_kg: f64,
    pub unit_cost_usd: f64,
    pub extended_cost_usd: f64,
    pub lead_time_days: u32,
    pub supply: SupplyKind,
    pub supplier_count: u32,
    pub material: String,
    pub max_depth: usize,
    pub occurrences: usize,
    pub single_source_risk: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BomSummary {
    pub lines: Vec<BomLine>,
    pub unique_parts: usize,
    pub total_instances: u64,
    pub total_mass_kg: f64,
    pub total_cost_usd: f64,
    pub critical_path_days: u32,
    pub make_count: usize,
    pub buy_count: usize,
    pub stock_count: usize,
    pub single_source_items: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum BomError {
    #[error("circular BOM reference detected: {0}")]
    Cycle(String),
    #[error("part code must not be empty")]
    EmptyPartCode,
    #[error("quantity for `{0}` must be at least 1")]
    ZeroQuantity(String),
    #[error("quantity overflow rolling up `{0}`")]
    QuantityOverflow(String),
    #[error("invalid {field} for `{part_code}`: {value}")]
    InvalidNumber {
        part_code: String,
        field: &'static str,
        value: String,
    },
    #[error("conflicting revision for `{part_code}`: `{first}` vs `{second}`")]
    ConflictingRevision {
        part_code: String,
        first: String,
        second: String,
    },
}

struct Accum {
    revision: String,
    description: String,
    total_quantity: u64,
    unit_mass_kg: f64,
    unit_cost_usd: f64,
    lead_time_days: u32,
    supply: SupplyKind,
    supplier_count: u32,
    material: String,
    max_depth: usize,
    occurrences: usize,
}

struct RollupState<'a> {
    lines: BTreeMap<String, Accum>,
    active_set: BTreeSet<&'a str>,
    active_stack: Vec<&'a str>,
}

fn qty_f64(value: u64) -> f64 {
    let hi = u32::try_from(value >> 32).unwrap_or(u32::MAX);
    let lo = u32::try_from(value & u64::from(u32::MAX)).unwrap_or(u32::MAX);
    f64::from(hi).mul_add(4_294_967_296.0, f64::from(lo))
}

fn check_non_negative(part_code: &str, field: &'static str, value: f64) -> Result<(), BomError> {
    if !value.is_finite() || value < 0.0 {
        return Err(BomError::InvalidNumber {
            part_code: part_code.to_owned(),
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

fn is_single_source(supply: SupplyKind, supplier_count: u32) -> bool {
    supply == SupplyKind::Buy && supplier_count <= 1
}

fn visit_item<'a>(
    item: &'a BomItem,
    parent_qty: u64,
    depth: usize,
    state: &mut RollupState<'a>,
) -> Result<u32, BomError> {
    let code = item.part_code.trim();
    if code.is_empty() {
        return Err(BomError::EmptyPartCode);
    }
    if item.quantity == 0 {
        return Err(BomError::ZeroQuantity(code.to_owned()));
    }
    check_non_negative(code, "unit_mass_kg", item.unit_mass_kg)?;
    check_non_negative(code, "unit_cost_usd", item.unit_cost_usd)?;

    if state.active_set.contains(code) {
        let mut chain = state.active_stack.clone();
        chain.push(code);
        return Err(BomError::Cycle(chain.join(" -> ")));
    }

    let scaled_qty = parent_qty
        .checked_mul(item.quantity)
        .ok_or_else(|| BomError::QuantityOverflow(code.to_owned()))?;

    if let Some(existing) = state.lines.get_mut(code) {
        if existing.revision != item.revision {
            return Err(BomError::ConflictingRevision {
                part_code: code.to_owned(),
                first: existing.revision.clone(),
                second: item.revision.clone(),
            });
        }
        existing.total_quantity = existing
            .total_quantity
            .checked_add(scaled_qty)
            .ok_or_else(|| BomError::QuantityOverflow(code.to_owned()))?;
        existing.max_depth = existing.max_depth.max(depth);
        existing.occurrences = existing.occurrences.saturating_add(1);
        existing.lead_time_days = existing.lead_time_days.max(item.lead_time_days);
        existing.supplier_count = existing.supplier_count.min(item.supplier_count);
    } else {
        state.lines.insert(
            code.to_owned(),
            Accum {
                revision: item.revision.clone(),
                description: item.description.clone(),
                total_quantity: scaled_qty,
                unit_mass_kg: item.unit_mass_kg,
                unit_cost_usd: item.unit_cost_usd,
                lead_time_days: item.lead_time_days,
                supply: item.supply,
                supplier_count: item.supplier_count,
                material: item.material.clone(),
                max_depth: depth,
                occurrences: 1,
            },
        );
    }

    state.active_set.insert(code);
    state.active_stack.push(code);
    let mut child_critical = 0_u32;
    for child in &item.children {
        let path_days = visit_item(child, scaled_qty, depth.saturating_add(1), state)?;
        child_critical = child_critical.max(path_days);
    }
    state.active_stack.pop();
    state.active_set.remove(code);

    Ok(item.lead_time_days.saturating_add(child_critical))
}

pub fn rollup_bom(items: &[BomItem]) -> Result<BomSummary, BomError> {
    let mut state = RollupState {
        lines: BTreeMap::new(),
        active_set: BTreeSet::new(),
        active_stack: Vec::new(),
    };
    let mut critical_path_days = 0_u32;
    for item in items {
        let branch_days = visit_item(item, 1, 0, &mut state)?;
        critical_path_days = critical_path_days.max(branch_days);
    }

    let mut lines = Vec::with_capacity(state.lines.len());
    let mut total_instances = 0_u64;
    let mut total_mass_kg = 0.0_f64;
    let mut total_cost_usd = 0.0_f64;
    let mut make_count = 0_usize;
    let mut buy_count = 0_usize;
    let mut stock_count = 0_usize;
    let mut single_source_items = Vec::new();

    for (part_code, entry) in state.lines {
        let qty = qty_f64(entry.total_quantity);
        let extended_mass_kg = entry.unit_mass_kg * qty;
        let extended_cost_usd = entry.unit_cost_usd * qty;
        let single_source_risk = is_single_source(entry.supply, entry.supplier_count);

        match entry.supply {
            SupplyKind::Make => make_count = make_count.saturating_add(1),
            SupplyKind::Buy => buy_count = buy_count.saturating_add(1),
            SupplyKind::Stock => stock_count = stock_count.saturating_add(1),
        }
        if single_source_risk {
            single_source_items.push(part_code.clone());
        }
        total_instances = total_instances.saturating_add(entry.total_quantity);
        total_mass_kg += extended_mass_kg;
        total_cost_usd += extended_cost_usd;

        lines.push(BomLine {
            part_code,
            revision: entry.revision,
            description: entry.description,
            total_quantity: entry.total_quantity,
            unit_mass_kg: entry.unit_mass_kg,
            extended_mass_kg,
            unit_cost_usd: entry.unit_cost_usd,
            extended_cost_usd,
            lead_time_days: entry.lead_time_days,
            supply: entry.supply,
            supplier_count: entry.supplier_count,
            material: entry.material,
            max_depth: entry.max_depth,
            occurrences: entry.occurrences,
            single_source_risk,
        });
    }

    let unique_parts = lines.len();
    Ok(BomSummary {
        lines,
        unique_parts,
        total_instances,
        total_mass_kg,
        total_cost_usd,
        critical_path_days,
        make_count,
        buy_count,
        stock_count,
        single_source_items,
    })
}

fn csv_escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        let escaped = field.replace('"', "\"\"");
        format!("\"{escaped}\"")
    } else {
        field.to_owned()
    }
}

#[must_use]
pub fn bom_to_csv(summary: &BomSummary) -> String {
    let mut out = String::new();
    out.add(format_args!(
        "part_code,revision,description,supply,material,total_quantity,unit_mass_kg,extended_mass_kg,unit_cost_usd,extended_cost_usd,lead_time_days,supplier_count,max_depth,occurrences,single_source_risk\r\n"
    ));
    for line in &summary.lines {
        out.add(format_args!(
            "{},{},{},{},{},{},{:.4},{:.4},{:.2},{:.2},{},{},{},{},{}\r\n",
            csv_escape(&line.part_code),
            csv_escape(&line.revision),
            csv_escape(&line.description),
            line.supply.as_str(),
            csv_escape(&line.material),
            line.total_quantity,
            line.unit_mass_kg,
            line.extended_mass_kg,
            line.unit_cost_usd,
            line.extended_cost_usd,
            line.lead_time_days,
            line.supplier_count,
            line.max_depth,
            line.occurrences,
            line.single_source_risk
        ));
    }
    out
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BomJob {
    items: Vec<BomItem>,
    #[serde(default)]
    mass_budget_kg: Option<f64>,
    #[serde(default)]
    cost_budget_usd: Option<f64>,
    #[serde(default)]
    max_lead_time_days: Option<u32>,
    #[serde(default)]
    allow_single_source: Option<bool>,
}

fn run(node: &Node, answer: &mut Answer) -> Result<(), Fault> {
    let job: BomJob = node.record(HINT, Scale::Metres)?;
    let summary = rollup_bom(&job.items).map_err(|error| Fault {
        path: node.path.clone(),
        message: error.to_string(),
        fix: "correct the BOM hierarchy, quantities, revisions or item values".to_owned(),
    })?;

    if let Some(limit) = job.mass_budget_kg {
        answer.findings.push(
            Finding::most(
                &node.path,
                "mass_budget_kg",
                summary.total_mass_kg,
                limit,
                "kg",
            )
            .say("total BOM mass"),
        );
    }
    if let Some(limit) = job.cost_budget_usd {
        answer.findings.push(
            Finding::most(
                &node.path,
                "cost_budget_usd",
                summary.total_cost_usd,
                limit,
                "USD",
            )
            .say("total BOM cost"),
        );
    }
    if let Some(limit) = job.max_lead_time_days {
        answer.findings.push(
            Finding::most(
                &node.path,
                "max_lead_time_days",
                f64::from(summary.critical_path_days),
                f64::from(limit),
                "days",
            )
            .say("critical-path lead time"),
        );
    }
    if job.allow_single_source == Some(false) {
        let count = qty_f64(u64::try_from(summary.single_source_items.len()).unwrap_or(u64::MAX));
        let say = if summary.single_source_items.is_empty() {
            "no single-source bought items".to_owned()
        } else {
            format!(
                "single-source bought items: {}",
                summary.single_source_items.join(", ")
            )
        };
        answer
            .findings
            .push(Finding::most(&node.path, "single_source_policy", count, 0.0, "items").say(say));
    }
    if job.mass_budget_kg.is_none()
        && job.cost_budget_usd.is_none()
        && job.max_lead_time_days.is_none()
        && job.allow_single_source.is_none()
    {
        answer.skipped.push(format!(
            "{} defines a BOM with {} unique parts and no policy limits",
            node.path, summary.unique_parts
        ));
    }
    Ok(())
}

fn check(design: &Design) -> Result<Answer, Fault> {
    let mut answer = Answer::default();
    for node in design.root.walk() {
        if node.hint(HINT, "items").is_some() {
            run(node, &mut answer)?;
        } else if node.fact(HINT).is_some() {
            answer.skipped.push(format!(
                "{} gives {HINT} no items list to roll up",
                node.path
            ));
        }
    }
    Ok(answer)
}

#[cfg(test)]
#[path = "bom.test.rs"]
mod tests;
