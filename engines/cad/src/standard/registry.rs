use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use super::domain::StandardDomain;
use super::infer::StandardId;
use super::ref_id::{StandardRef, StandardStatus};

const CATALOG_TSV: &str = include_str!("../../../../std/standards/catalog.tsv");
const EQUIVALENCE_TSV: &str = include_str!("../../../../std/standards/equivalence.tsv");
const MAX_CHAIN_STEPS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EquivalenceRelation {
    Idt,
    Mod,
    Neq,
    SupersededBy,
}

impl EquivalenceRelation {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Idt => "IDT",
            Self::Mod => "MOD",
            Self::Neq => "NEQ",
            Self::SupersededBy => "SUPERSEDED_BY",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "IDT" => Some(Self::Idt),
            "MOD" => Some(Self::Mod),
            "NEQ" => Some(Self::Neq),
            "SUPERSEDED_BY" => Some(Self::SupersededBy),
            _ => None,
        }
    }

    #[must_use]
    pub const fn preserves_domain(self) -> bool {
        matches!(self, Self::Idt | Self::SupersededBy)
    }

    #[must_use]
    pub const fn follows_canonical(self) -> bool {
        matches!(self, Self::Idt | Self::Mod | Self::SupersededBy)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandardEntry {
    pub reference: StandardRef,
    pub raw_ref: String,
    pub body: StandardId,
    pub ics: String,
    pub domain: StandardDomain,
    pub status: StandardStatus,
    pub title_en: String,
    pub title_vi: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquivalenceEdge {
    pub from_ref: String,
    pub relation: EquivalenceRelation,
    pub to_ref: String,
    pub domain: StandardDomain,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolution {
    pub input: StandardRef,
    pub canonical: StandardRef,
    pub canonical_raw: String,
    pub canonical_entry: Option<StandardEntry>,
    pub chain: Vec<EquivalenceEdge>,
    pub cycle_detected: bool,
    pub superseded_by: Option<StandardRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslatedRef {
    pub reference: StandardRef,
    pub raw_ref: String,
    pub entry: Option<StandardEntry>,
    pub relation: EquivalenceRelation,
    pub path: Vec<EquivalenceEdge>,
    pub direct: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefIssueKind {
    UnknownRef,
    DomainMismatch,
    SupersededLegacy,
    Withdrawn,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefCheck {
    pub reference: StandardRef,
    pub entry: Option<StandardEntry>,
    pub valid: bool,
    pub issue: Option<RefIssueKind>,
    pub message: String,
    pub suggestion: Option<String>,
    pub replacement: Option<StandardRef>,
}

#[derive(Clone, Debug, Default)]
pub struct StandardRegistry {
    entries: Vec<StandardEntry>,
    edges: Vec<EquivalenceEdge>,
    by_raw: BTreeMap<String, usize>,
    by_base: BTreeMap<String, usize>,
    outgoing: BTreeMap<String, Vec<usize>>,
    incoming: BTreeMap<String, Vec<usize>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EdgeDir {
    Outgoing,
    Incoming,
}

fn norm_key(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

fn weaker_relation(a: EquivalenceRelation, b: EquivalenceRelation) -> EquivalenceRelation {
    let rank = |r: EquivalenceRelation| match r {
        EquivalenceRelation::Idt => 0_u8,
        EquivalenceRelation::SupersededBy => 1,
        EquivalenceRelation::Mod => 2,
        EquivalenceRelation::Neq => 3,
    };
    if rank(a) >= rank(b) { a } else { b }
}

fn missing_ref(r: &StandardRef, suggestion: Option<String>) -> RefCheck {
    let message = match &suggestion {
        Some(near) => format!("unknown standard `{r}`; did you mean `{near}`?"),
        None => format!("unknown standard `{r}`"),
    };
    RefCheck {
        reference: r.clone(),
        entry: None,
        valid: false,
        issue: Some(RefIssueKind::UnknownRef),
        message,
        suggestion,
        replacement: None,
    }
}

impl StandardRegistry {
    #[must_use]
    pub fn global() -> &'static Self {
        static REGISTRY: LazyLock<StandardRegistry> = LazyLock::new(|| {
            StandardRegistry::parse_tsv(CATALOG_TSV, EQUIVALENCE_TSV).unwrap_or_default()
        });
        &REGISTRY
    }

    pub fn parse_tsv(catalog_tsv: &str, equivalence_tsv: &str) -> Result<Self, String> {
        let mut entries = Vec::new();
        let mut by_raw = BTreeMap::new();
        let mut by_base = BTreeMap::new();
        for (idx, line) in catalog_tsv.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || idx == 0 && trimmed.starts_with("ref\t") {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            let [
                raw_col,
                body_col,
                ics_col,
                domain_col,
                status_col,
                en_col,
                vi_col,
            ] = cols.as_slice()
            else {
                return Err(format!(
                    "catalog.tsv:{}: expected 7 columns, got {}",
                    idx + 1,
                    cols.len()
                ));
            };
            let raw_ref = raw_col.trim();
            let reference =
                StandardRef::parse(raw_ref).map_err(|e| format!("catalog.tsv:{}: {e}", idx + 1))?;
            let body = StandardId::parse(body_col)
                .ok_or_else(|| format!("catalog.tsv:{}: unknown body `{body_col}`", idx + 1))?;
            let domain = StandardDomain::parse(domain_col)
                .ok_or_else(|| format!("catalog.tsv:{}: unknown domain `{domain_col}`", idx + 1))?;
            let status = StandardStatus::parse(status_col)
                .ok_or_else(|| format!("catalog.tsv:{}: unknown status `{status_col}`", idx + 1))?;
            let pos = entries.len();
            by_raw.insert(norm_key(raw_ref), pos);
            by_base.entry(reference.base_key()).or_insert(pos);
            entries.push(StandardEntry {
                reference,
                raw_ref: raw_ref.to_owned(),
                body,
                ics: ics_col.trim().to_owned(),
                domain,
                status,
                title_en: en_col.trim().to_owned(),
                title_vi: vi_col.trim().to_owned(),
            });
        }
        let mut edges = Vec::new();
        let mut outgoing: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut incoming: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (idx, line) in equivalence_tsv.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || idx == 0 && trimmed.starts_with("from_ref\t") {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            let [from_col, rel_col, to_col, domain_col, note_col] = cols.as_slice() else {
                return Err(format!(
                    "equivalence.tsv:{}: expected 5 columns, got {}",
                    idx + 1,
                    cols.len()
                ));
            };
            let from_ref = from_col.trim();
            let relation = EquivalenceRelation::parse(rel_col).ok_or_else(|| {
                format!("equivalence.tsv:{}: unknown relation `{rel_col}`", idx + 1)
            })?;
            let to_ref = to_col.trim();
            let domain = StandardDomain::parse(domain_col).ok_or_else(|| {
                format!("equivalence.tsv:{}: unknown domain `{domain_col}`", idx + 1)
            })?;
            let pos = edges.len();
            outgoing.entry(norm_key(from_ref)).or_default().push(pos);
            incoming.entry(norm_key(to_ref)).or_default().push(pos);
            edges.push(EquivalenceEdge {
                from_ref: from_ref.to_owned(),
                relation,
                to_ref: to_ref.to_owned(),
                domain,
                note: note_col.trim().to_owned(),
            });
        }
        Ok(Self {
            entries,
            edges,
            by_raw,
            by_base,
            outgoing,
            incoming,
        })
    }

    #[must_use]
    pub fn entries(&self) -> &[StandardEntry] {
        &self.entries
    }

    #[must_use]
    pub fn edges(&self) -> &[EquivalenceEdge] {
        &self.edges
    }

    #[must_use]
    pub fn lookup(&self, r: &StandardRef) -> Option<&StandardEntry> {
        if let Some(&idx) = self.by_raw.get(&norm_key(&r.canonical_string())) {
            return self.entries.get(idx);
        }
        if r.year.is_some()
            && let Some(e) = self
                .entries
                .iter()
                .find(|e| e.reference.matches_base(r) && e.reference.year == r.year)
        {
            return Some(e);
        }
        if let Some(&idx) = self.by_base.get(&r.base_key()) {
            return self.entries.get(idx);
        }
        self.entries
            .iter()
            .find(|entry| entry.reference.matches_base(r))
    }

    #[must_use]
    pub fn lookup_str(&self, raw: &str) -> Option<&StandardEntry> {
        if let Some(&idx) = self.by_raw.get(&norm_key(raw)) {
            return self.entries.get(idx);
        }
        StandardRef::parse(raw).ok().and_then(|r| self.lookup(&r))
    }

    fn key_for_ref(&self, r: &StandardRef) -> String {
        if let Some(entry) = self.lookup(r) {
            return norm_key(&entry.raw_ref);
        }
        norm_key(&r.canonical_string())
    }

    fn pick_canonical_edge(&self, key: &str) -> Option<&EquivalenceEdge> {
        let indices = self.outgoing.get(key)?;
        for wanted in [
            EquivalenceRelation::SupersededBy,
            EquivalenceRelation::Idt,
            EquivalenceRelation::Mod,
        ] {
            if let Some(edge) = indices
                .iter()
                .filter_map(|&idx| self.edges.get(idx))
                .find(|e| e.relation == wanted)
            {
                return Some(edge);
            }
        }
        None
    }

    #[must_use]
    pub fn resolve_canonical(&self, r: &StandardRef) -> Resolution {
        let mut current_key = self.key_for_ref(r);
        let entry = self.lookup(r);
        let mut current_raw = entry.map_or_else(|| r.canonical_string(), |e| e.raw_ref.clone());
        let mut current_ref = entry.map_or_else(|| r.clone(), |e| e.reference.clone());
        let mut visited = BTreeSet::from([current_key.clone()]);
        let mut chain = Vec::new();
        let mut cycle_detected = false;
        let mut superseded_by = None;

        for _ in 0..MAX_CHAIN_STEPS {
            let Some(edge) = self.pick_canonical_edge(&current_key) else {
                break;
            };
            let next_key = norm_key(&edge.to_ref);
            let next_ref = StandardRef::parse(&edge.to_ref).unwrap_or_else(|_| current_ref.clone());
            if edge.relation == EquivalenceRelation::SupersededBy && superseded_by.is_none() {
                superseded_by = Some(next_ref.clone());
            }
            chain.push(edge.clone());
            if !visited.insert(next_key.clone()) {
                cycle_detected = true;
                break;
            }
            current_key = next_key;
            current_raw.clone_from(&edge.to_ref);
            current_ref = next_ref;
        }
        let canonical_entry = self
            .by_raw
            .get(&current_key)
            .and_then(|&idx| self.entries.get(idx))
            .cloned();
        Resolution {
            input: r.clone(),
            canonical: current_ref,
            canonical_raw: current_raw,
            canonical_entry,
            chain,
            cycle_detected,
            superseded_by,
        }
    }

    fn push_edges(
        &self,
        indices: Option<&Vec<usize>>,
        incoming: EdgeDir,
        rel_so_far: EquivalenceRelation,
        path: &[EquivalenceEdge],
        visited: &mut BTreeSet<String>,
        queue: &mut VecDeque<(String, EquivalenceRelation, Vec<EquivalenceEdge>)>,
    ) {
        let Some(indices) = indices else { return };
        for &idx in indices {
            let Some(edge) = self.edges.get(idx) else {
                continue;
            };
            if incoming == EdgeDir::Incoming && edge.relation == EquivalenceRelation::SupersededBy {
                continue;
            }
            let next_raw = match incoming {
                EdgeDir::Incoming => &edge.from_ref,
                EdgeDir::Outgoing => &edge.to_ref,
            };
            let next = norm_key(next_raw);
            if visited.insert(next.clone()) {
                let mut next_path = path.to_vec();
                next_path.push(edge.clone());
                queue.push_back((next, weaker_relation(rel_so_far, edge.relation), next_path));
            }
        }
    }

    #[must_use]
    pub fn translate(&self, r: &StandardRef, target: StandardId) -> Vec<TranslatedRef> {
        let start_key = self.key_for_ref(r);
        let mut queue = VecDeque::from([(start_key.clone(), EquivalenceRelation::Idt, Vec::new())]);
        let mut visited = BTreeSet::from([start_key]);
        let mut out = Vec::new();
        let mut seen_out = BTreeSet::new();

        while let Some((cur, rel_so_far, path)) = queue.pop_front() {
            if !path.is_empty()
                && let Some(&idx) = self.by_raw.get(&cur)
                && let Some(entry) = self.entries.get(idx)
                && entry.body == target
                && seen_out.insert(cur.clone())
            {
                out.push(TranslatedRef {
                    reference: entry.reference.clone(),
                    raw_ref: entry.raw_ref.clone(),
                    entry: Some(entry.clone()),
                    relation: rel_so_far,
                    direct: path.len() == 1,
                    path: path.clone(),
                });
            }
            if path.len() >= 4 {
                continue;
            }
            self.push_edges(
                self.outgoing.get(&cur),
                EdgeDir::Outgoing,
                rel_so_far,
                &path,
                &mut visited,
                &mut queue,
            );
            self.push_edges(
                self.incoming.get(&cur),
                EdgeDir::Incoming,
                rel_so_far,
                &path,
                &mut visited,
                &mut queue,
            );
        }
        out
    }

    #[must_use]
    pub fn suggest_nearest(&self, raw: &str) -> Option<String> {
        let query = raw.trim().to_ascii_uppercase();
        let candidates = self.entries.iter().map(|e| e.raw_ref.as_str());
        arc_syntax::nearest(&query, candidates).map(str::to_owned)
    }

    #[must_use]
    pub fn check_ref(&self, r: &StandardRef, expected_domain: Option<StandardDomain>) -> RefCheck {
        let Some(entry) = self.lookup(r) else {
            return missing_ref(r, self.suggest_nearest(&r.canonical_string()));
        };
        if let Some(expected) = expected_domain
            && entry.domain != expected
        {
            return RefCheck {
                reference: r.clone(),
                entry: Some(entry.clone()),
                valid: false,
                issue: Some(RefIssueKind::DomainMismatch),
                message: format!(
                    "standard `{}` belongs to domain `{}`, expected `{}`",
                    entry.raw_ref, entry.domain, expected
                ),
                suggestion: None,
                replacement: None,
            };
        }
        if entry.status == StandardStatus::Withdrawn {
            let resolution = self.resolve_canonical(&entry.reference);
            return RefCheck {
                reference: r.clone(),
                entry: Some(entry.clone()),
                valid: false,
                issue: Some(RefIssueKind::Withdrawn),
                message: format!("standard `{}` has been withdrawn", entry.raw_ref),
                suggestion: resolution.superseded_by.as_ref().map(ToString::to_string),
                replacement: resolution.superseded_by,
            };
        }
        if entry.status == StandardStatus::Superseded {
            let resolution = self.resolve_canonical(&entry.reference);
            let repl = resolution.superseded_by;
            let message = match &repl {
                Some(next) => format!("standard `{}` is superseded; use `{next}`", entry.raw_ref),
                None => format!("standard `{}` is superseded", entry.raw_ref),
            };
            return RefCheck {
                reference: r.clone(),
                entry: Some(entry.clone()),
                valid: false,
                issue: Some(RefIssueKind::SupersededLegacy),
                message,
                suggestion: repl.as_ref().map(ToString::to_string),
                replacement: repl,
            };
        }
        RefCheck {
            reference: r.clone(),
            entry: Some(entry.clone()),
            valid: true,
            issue: None,
            message: format!("{} ({})", entry.raw_ref, entry.title_en),
            suggestion: None,
            replacement: None,
        }
    }

    pub fn validate_acyclic(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        for edge in &self.edges {
            if StandardRef::parse(&edge.from_ref).is_err() {
                errors.push(format!("invalid from_ref `{}`", edge.from_ref));
            }
            if StandardRef::parse(&edge.to_ref).is_err() {
                errors.push(format!("invalid to_ref `{}`", edge.to_ref));
            }
            if !self.by_raw.contains_key(&norm_key(&edge.from_ref)) {
                errors.push(format!(
                    "from_ref `{}` missing from catalog.tsv",
                    edge.from_ref
                ));
            }
            if !self.by_raw.contains_key(&norm_key(&edge.to_ref)) {
                errors.push(format!("to_ref `{}` missing from catalog.tsv", edge.to_ref));
            }
        }
        let mut color: BTreeMap<String, u8> = BTreeMap::new();
        let keys: Vec<String> = self.outgoing.keys().cloned().collect();
        for key in keys {
            if color.get(&key).copied().unwrap_or(0) == 0 {
                self.dfs_cycle(&key, &mut color, &mut errors);
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    fn dfs_cycle(&self, node: &str, color: &mut BTreeMap<String, u8>, errors: &mut Vec<String>) {
        color.insert(node.to_owned(), 1);
        if let Some(indices) = self.outgoing.get(node) {
            for &idx in indices {
                if let Some(edge) = self.edges.get(idx) {
                    let next = norm_key(&edge.to_ref);
                    match color.get(&next).copied().unwrap_or(0) {
                        1 => errors.push(format!(
                            "cycle detected on edge `{}` -> `{}`",
                            edge.from_ref, edge.to_ref
                        )),
                        0 => self.dfs_cycle(&next, color, errors),
                        _ => {}
                    }
                }
            }
        }
        color.insert(node.to_owned(), 2);
    }

    pub fn validate_idt_domains(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        for edge in &self.edges {
            if edge.relation != EquivalenceRelation::Idt {
                continue;
            }
            let from = self
                .by_raw
                .get(&norm_key(&edge.from_ref))
                .and_then(|&i| self.entries.get(i));
            let to = self
                .by_raw
                .get(&norm_key(&edge.to_ref))
                .and_then(|&i| self.entries.get(i));
            if let (Some(f), Some(t)) = (from, to)
                && (f.domain != t.domain || f.domain != edge.domain)
            {
                errors.push(format!(
                    "IDT domain mismatch on `{}` ({}) -> `{}` ({}) [edge={}]",
                    edge.from_ref, f.domain, edge.to_ref, t.domain, edge.domain
                ));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

#[cfg(test)]
#[path = "registry.test.rs"]
mod tests;
