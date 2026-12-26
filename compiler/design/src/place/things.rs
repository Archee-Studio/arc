use std::collections::HashMap;

use super::{Child, Placed};

pub(super) struct Things {
    pub(super) rows: Vec<(String, usize)>,
    pub(super) positions: HashMap<String, usize>,
}

impl Things {
    pub(super) fn new(rows: Vec<(String, usize)>) -> Self {
        let mut positions = HashMap::with_capacity(rows.len());
        for (i, (name, _)) in rows.iter().enumerate() {
            positions.entry(name.clone()).or_insert(i);
        }
        Self { rows, positions }
    }

    pub(super) fn position(&self, name: &str) -> Option<usize> {
        self.positions.get(name).copied()
    }

    pub(super) fn get(&self, index: usize) -> Option<&(String, usize)> {
        self.rows.get(index)
    }
}

impl Placed {
    pub(crate) fn child(&self, name: &str) -> Option<&Child> {
        self.children.get(*self.positions.get(name)?)
    }
}

pub(super) trait Lookup {
    fn locate(&self, name: &str) -> Option<(usize, usize)>;
    fn names(&self) -> impl Iterator<Item = &str> + Clone;
}

impl Lookup for Things {
    fn locate(&self, name: &str) -> Option<(usize, usize)> {
        let index = self.position(name)?;
        Some((index, self.get(index)?.1))
    }
    fn names(&self) -> impl Iterator<Item = &str> + Clone {
        self.rows.iter().map(|(name, _)| name.as_str())
    }
}

impl Lookup for Placed {
    fn locate(&self, name: &str) -> Option<(usize, usize)> {
        let index = *self.positions.get(name)?;
        Some((index, self.children.get(index)?.id))
    }
    fn names(&self) -> impl Iterator<Item = &str> + Clone {
        self.children.iter().map(|child| child.name.as_str())
    }
}

#[cfg(test)]
#[path = "things.test.rs"]
mod tests;
