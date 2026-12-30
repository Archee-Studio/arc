use std::collections::{BTreeMap, VecDeque};

use crate::provenance::graph::{ProvId, ProvenanceGraph};
use crate::provenance::norm_ref::NormRef;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CitationRecord {
    pub id: ProvId,
    pub reference: NormRef,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditionUsage {
    pub edition: String,
    pub nodes: Vec<ProvId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditionConflict {
    pub body: String,
    pub code: String,
    pub editions: Vec<EditionUsage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CitationAudit {
    pub citations: Vec<CitationRecord>,
    pub undated: Vec<CitationRecord>,
    pub edition_conflicts: Vec<EditionConflict>,
}

impl CitationAudit {
    #[must_use]
    pub fn has_warnings(&self) -> bool {
        !self.undated.is_empty() || !self.edition_conflicts.is_empty()
    }
}

struct FamilyEditions {
    body: String,
    code: String,
    editions: BTreeMap<String, Vec<ProvId>>,
}

impl ProvenanceGraph {
    #[must_use]
    pub fn audit_citations(&self) -> CitationAudit {
        let mut citations = Vec::new();
        let mut undated = Vec::new();
        let mut dated_groups: BTreeMap<(String, String), FamilyEditions> = BTreeMap::new();

        for (idx, origin) in self.origins.iter().enumerate() {
            let Some(reference) = origin.norm_ref() else {
                continue;
            };
            let Ok(raw_id) = u32::try_from(idx) else {
                continue;
            };
            let id = ProvId(raw_id);
            let record = CitationRecord {
                id,
                reference: reference.clone(),
            };
            if let Some(edition) = &reference.edition {
                let key = reference.family_key();
                let entry = dated_groups.entry(key).or_insert_with(|| FamilyEditions {
                    body: reference.body.clone(),
                    code: reference.code.clone(),
                    editions: BTreeMap::new(),
                });
                entry.editions.entry(edition.clone()).or_default().push(id);
            } else {
                undated.push(record.clone());
            }
            citations.push(record);
        }

        let mut edition_conflicts = Vec::new();
        for group in dated_groups.into_values() {
            if group.editions.len() < 2 {
                continue;
            }
            let editions = group
                .editions
                .into_iter()
                .map(|(edition, mut nodes)| {
                    nodes.sort_unstable();
                    nodes.dedup();
                    EditionUsage { edition, nodes }
                })
                .collect();
            edition_conflicts.push(EditionConflict {
                body: group.body,
                code: group.code,
                editions,
            });
        }

        CitationAudit {
            citations,
            undated,
            edition_conflicts,
        }
    }

    #[must_use]
    pub fn blame_chain(&self, id: ProvId) -> Vec<ProvId> {
        let Some(start_idx) = usize::try_from(id.0).ok() else {
            return Vec::new();
        };
        if start_idx >= self.origins.len() {
            return Vec::new();
        }
        let mut visited = vec![false; self.origins.len()];
        let mut queue = VecDeque::new();
        let mut roots = Vec::new();

        if let Some(flag) = visited.get_mut(start_idx) {
            *flag = true;
        }
        queue.push_back(id);

        while let Some(current) = queue.pop_front() {
            if let Some(origin) = self.origin(current)
                && origin.is_root()
            {
                roots.push(current);
            }
            for &upstream in self.upstream(current) {
                let Some(up_idx) = usize::try_from(upstream.0).ok() else {
                    continue;
                };
                let Some(flag) = visited.get_mut(up_idx) else {
                    continue;
                };
                if !*flag {
                    *flag = true;
                    queue.push_back(upstream);
                }
            }
        }

        roots.sort_unstable();
        roots.dedup();
        roots
    }
}
