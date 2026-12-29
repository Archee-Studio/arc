use std::collections::{BTreeMap, VecDeque};

use crate::front::provenance::graph::{ProvId, ProvenanceGraph};
use crate::front::provenance::norm_ref::NormRef;
use crate::front::provenance::origin::Origin;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssumptionImpact {
    pub id: ProvId,
    pub note: String,
    pub direct_dependents: u32,
    pub downstream_count: u32,
    pub downstream_ids: Vec<ProvId>,
}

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
    pub fn rank_assumptions(&self) -> Vec<AssumptionImpact> {
        let mut impacts = Vec::new();
        for (idx, origin) in self.origins.iter().enumerate() {
            let Origin::Assumed(note) = origin else {
                continue;
            };
            let Ok(raw_id) = u32::try_from(idx) else {
                continue;
            };
            let id = ProvId(raw_id);
            let direct = u32::try_from(self.downstream(id).len()).unwrap_or(u32::MAX);
            let downstream_ids = self.collect_downstream(id);
            let downstream_count = u32::try_from(downstream_ids.len()).unwrap_or(u32::MAX);
            impacts.push(AssumptionImpact {
                id,
                note: note.clone(),
                direct_dependents: direct,
                downstream_count,
                downstream_ids,
            });
        }
        impacts.sort_unstable_by(|a, b| {
            b.downstream_count
                .cmp(&a.downstream_count)
                .then_with(|| b.direct_dependents.cmp(&a.direct_dependents))
                .then_with(|| a.id.cmp(&b.id))
        });
        impacts
    }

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

    fn collect_downstream(&self, root: ProvId) -> Vec<ProvId> {
        let Some(root_idx) = usize::try_from(root.0).ok() else {
            return Vec::new();
        };
        if root_idx >= self.origins.len() {
            return Vec::new();
        }
        let mut visited = vec![false; self.origins.len()];
        let mut queue = VecDeque::new();
        let mut reached = Vec::new();

        if let Some(flag) = visited.get_mut(root_idx) {
            *flag = true;
        }
        queue.push_back(root);

        while let Some(current) = queue.pop_front() {
            for &next in self.downstream(current) {
                let Some(next_idx) = usize::try_from(next.0).ok() else {
                    continue;
                };
                let Some(flag) = visited.get_mut(next_idx) else {
                    continue;
                };
                if !*flag {
                    *flag = true;
                    reached.push(next);
                    queue.push_back(next);
                }
            }
        }

        reached.sort_unstable();
        reached
    }
}
