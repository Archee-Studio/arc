#[path = "graph/csr.rs"]
mod csr;
#[path = "graph/walk.rs"]
mod walk;

use std::collections::{BTreeMap, BTreeSet};

use self::csr::{CsrGraph, slice_csr};
use crate::library::Library;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum WaveError<E> {
    #[default]
    Empty,
    Cycle(Vec<String>),
    Eval(E),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DepGraph {
    files: BTreeSet<String>,
    file_graph: CsrGraph,
    part_graph: CsrGraph,
    fact_graph: CsrGraph,
    part_file_id: Vec<u32>,
    file_part_offsets: Vec<u32>,
    file_part_ids: Vec<u32>,
    part_facts: Vec<Vec<String>>,
    part_short_index: BTreeMap<String, Option<u32>>,
}

impl DepGraph {
    #[must_use]
    pub fn from_library(library: &Library) -> Self {
        walk::build_from_library(library)
    }

    #[must_use]
    pub fn files(&self) -> &BTreeSet<String> {
        &self.files
    }

    #[must_use]
    pub fn file_of_part(&self, part: &str) -> Option<&str> {
        let pid = self.resolve_part_id(part)?;
        let idx = usize::try_from(pid).ok()?;
        let fid = self.part_file_id.get(idx).copied()?;
        self.file_graph.name_of(fid)
    }

    #[must_use]
    pub fn parts_in_file(&self, file: &str) -> BTreeSet<String> {
        let Some(fid) = self.file_graph.id_of(file) else {
            return BTreeSet::new();
        };
        slice_csr(&self.file_part_offsets, &self.file_part_ids, fid)
            .iter()
            .filter_map(|&pid| self.part_graph.name_of(pid).map(str::to_owned))
            .collect()
    }

    #[must_use]
    pub fn facts_of_part(&self, part: &str) -> BTreeSet<String> {
        let Some(pid) = self.resolve_part_id(part) else {
            return BTreeSet::new();
        };
        let Some(idx) = usize::try_from(pid).ok() else {
            return BTreeSet::new();
        };
        self.part_facts
            .get(idx)
            .map_or_else(BTreeSet::new, |list| list.iter().cloned().collect())
    }

    #[must_use]
    pub fn file_deps(&self, file: &str) -> BTreeSet<String> {
        self.file_graph.fwd_set(file)
    }

    #[must_use]
    pub fn part_deps(&self, part: &str) -> BTreeSet<String> {
        self.resolve_part_id(part)
            .map_or_else(BTreeSet::new, |id| self.part_graph.fwd_set_by_id(id))
    }

    #[must_use]
    pub fn fact_deps(&self, fact: &str) -> BTreeSet<String> {
        self.fact_graph.fwd_set(fact)
    }

    #[must_use]
    pub fn affected_files(&self, changed_file: &str) -> BTreeSet<String> {
        if self.files.contains(changed_file) {
            self.file_graph.closure_rev(changed_file)
        } else {
            BTreeSet::new()
        }
    }

    #[must_use]
    pub fn affected_parts(&self, changed_part: &str) -> BTreeSet<String> {
        self.resolve_part_id(changed_part)
            .map_or_else(BTreeSet::new, |id| self.part_graph.closure_rev_by_id(id))
    }

    #[must_use]
    pub fn affected_facts(&self, changed_fact: &str) -> BTreeSet<String> {
        self.fact_graph.closure_rev(changed_fact)
    }

    pub fn eval_waves(&self) -> Result<Vec<Vec<String>>, Vec<String>> {
        self.part_graph.topo_waves()
    }

    pub fn eval_file_waves(&self) -> Result<Vec<Vec<String>>, Vec<String>> {
        self.file_graph.topo_waves()
    }

    pub fn eval_parallel_waves<T, E, F>(&self, eval: F) -> Result<BTreeMap<String, T>, WaveError<E>>
    where
        T: Send + Sync,
        E: Send,
        F: Fn(&str, &BTreeMap<String, T>) -> Result<T, E> + Sync,
    {
        let waves = self.eval_waves().map_err(WaveError::Cycle)?;
        let mut results: BTreeMap<String, T> = BTreeMap::new();
        for wave in waves {
            if wave.is_empty() {
                return Err(WaveError::Empty);
            }
            if wave.len() == 1 {
                let part = wave.first().ok_or(WaveError::Empty)?;
                let value = eval(part, &results).map_err(WaveError::Eval)?;
                results.insert(part.clone(), value);
                continue;
            }
            let snap = &results;
            let eval_ref = &eval;
            use rayon::prelude::{IntoParallelRefIterator, ParallelIterator};
            let mut batch: Vec<(String, Result<T, E>)> = wave
                .par_iter()
                .map(|p| (p.clone(), eval_ref(p.as_str(), snap)))
                .collect();
            if batch.len() != wave.len() {
                return Err(WaveError::Empty);
            }
            batch.sort_by(|a, b| a.0.cmp(&b.0));
            for (part, outcome) in batch {
                results.insert(part, outcome.map_err(WaveError::Eval)?);
            }
        }
        Ok(results)
    }

    fn resolve_part_id(&self, part: &str) -> Option<u32> {
        if let Some(id) = self.part_graph.id_of(part) {
            return Some(id);
        }
        if let Some(entry) = self.part_short_index.get(part) {
            return *entry;
        }
        if part.contains("::") {
            let suffix = format!("::{part}");
            let mut hits = self
                .part_graph
                .names()
                .iter()
                .enumerate()
                .filter(|(_, k)| k.ends_with(&suffix));
            let (first, _) = hits.next()?;
            return hits.next().is_none().then_some(u32::try_from(first).ok()?);
        }
        None
    }
}

#[cfg(test)]
#[path = "graph.test.rs"]
mod tests;
