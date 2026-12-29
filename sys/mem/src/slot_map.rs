use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use crate::error::MemError;

pub struct SlotKey<T> {
    index: u32,
    generation: u32,
    marker: PhantomData<fn() -> T>,
}

impl<T> SlotKey<T> {
    #[must_use]
    pub const fn from_parts(index: u32, generation: u32) -> Self {
        Self {
            index,
            generation,
            marker: PhantomData,
        }
    }

    #[must_use]
    pub const fn index(self) -> u32 {
        self.index
    }

    #[must_use]
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

impl<T> Copy for SlotKey<T> {}

impl<T> Clone for SlotKey<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> PartialEq for SlotKey<T> {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && self.generation == other.generation
    }
}

impl<T> Eq for SlotKey<T> {}

impl<T> PartialOrd for SlotKey<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for SlotKey<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.index, self.generation).cmp(&(other.index, other.generation))
    }
}

impl<T> Hash for SlotKey<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.index.hash(state);
        self.generation.hash(state);
    }
}

impl<T> fmt::Debug for SlotKey<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SlotKey")
            .field("index", &self.index)
            .field("generation", &self.generation)
            .finish()
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum SlotState {
    Occupied,
    Vacant { next_free: Option<u32> },
    Retired,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
struct SlotMeta {
    generation: u32,
    state: SlotState,
}

pub struct SlotMap<T> {
    meta: Vec<SlotMeta>,
    values: Vec<Option<T>>,
    free_head: Option<u32>,
    len: usize,
    retired: usize,
}

impl<T> SlotMap<T> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            meta: Vec::new(),
            values: Vec::new(),
            free_head: None,
            len: 0,
            retired: 0,
        }
    }

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            meta: Vec::with_capacity(capacity),
            values: Vec::with_capacity(capacity),
            free_head: None,
            len: 0,
            retired: 0,
        }
    }

    pub fn insert(&mut self, value: T) -> Result<SlotKey<T>, MemError> {
        if let Some(free_idx) = self.free_head {
            let slot_pos = usize::try_from(free_idx).map_err(|_err| MemError::IndexOverflow)?;
            let meta_len = self.meta.len();
            let Some(meta) = self.meta.get_mut(slot_pos) else {
                return Err(MemError::IndexOutOfBounds {
                    index: slot_pos,
                    len: meta_len,
                });
            };
            let next_free = match meta.state {
                SlotState::Vacant { next_free } => next_free,
                SlotState::Occupied | SlotState::Retired => {
                    return Err(MemError::SlotMapFull { capacity: u32::MAX });
                }
            };
            let val_len = self.values.len();
            let Some(slot_val) = self.values.get_mut(slot_pos) else {
                return Err(MemError::IndexOutOfBounds {
                    index: slot_pos,
                    len: val_len,
                });
            };
            meta.state = SlotState::Occupied;
            *slot_val = Some(value);
            self.free_head = next_free;
            self.len = self.len.saturating_add(1);
            return Ok(SlotKey::from_parts(free_idx, meta.generation));
        }

        let index = u32::try_from(self.meta.len()).map_err(|_err| MemError::SlotMapFull {
            capacity: u32::MAX,
        })?;
        if index == u32::MAX {
            return Err(MemError::SlotMapFull { capacity: u32::MAX });
        }
        let generation = 1;
        self.meta.push(SlotMeta {
            generation,
            state: SlotState::Occupied,
        });
        self.values.push(Some(value));
        self.len = self.len.saturating_add(1);
        Ok(SlotKey::from_parts(index, generation))
    }

    #[must_use]
    pub fn get(&self, key: SlotKey<T>) -> Option<&T> {
        let index = usize::try_from(key.index).ok()?;
        let meta = self.meta.get(index)?;
        if meta.generation != key.generation || meta.state != SlotState::Occupied {
            return None;
        }
        self.values.get(index)?.as_ref()
    }

    #[must_use]
    pub fn get_mut(&mut self, key: SlotKey<T>) -> Option<&mut T> {
        let index = usize::try_from(key.index).ok()?;
        let meta = self.meta.get(index)?;
        if meta.generation != key.generation || meta.state != SlotState::Occupied {
            return None;
        }
        self.values.get_mut(index)?.as_mut()
    }

    #[must_use]
    pub fn contains_key(&self, key: SlotKey<T>) -> bool {
        let Some(index) = usize::try_from(key.index).ok() else {
            return false;
        };
        let Some(meta) = self.meta.get(index) else {
            return false;
        };
        meta.generation == key.generation && meta.state == SlotState::Occupied
    }

    pub fn remove(&mut self, key: SlotKey<T>) -> Option<T> {
        let index = usize::try_from(key.index).ok()?;
        let meta = self.meta.get_mut(index)?;
        if meta.generation != key.generation || meta.state != SlotState::Occupied {
            return None;
        }
        let removed = self.values.get_mut(index)?.take()?;
        match meta.generation.checked_add(1) {
            Some(next_gen) => {
                meta.generation = next_gen;
                meta.state = SlotState::Vacant {
                    next_free: self.free_head,
                };
                self.free_head = Some(key.index);
            }
            None => {
                meta.state = SlotState::Retired;
                self.retired = self.retired.saturating_add(1);
            }
        }
        self.len = self.len.saturating_sub(1);
        Some(removed)
    }

    pub fn clear(&mut self) {
        let mut new_free_head: Option<u32> = None;
        let mut retired = 0_usize;
        for ((idx, meta), slot_val) in self.meta.iter_mut().enumerate().zip(self.values.iter_mut())
        {
            let Ok(slot_idx) = u32::try_from(idx) else {
                continue;
            };
            *slot_val = None;
            match meta.state {
                SlotState::Occupied => match meta.generation.checked_add(1) {
                    Some(next_gen) => {
                        meta.generation = next_gen;
                        meta.state = SlotState::Vacant {
                            next_free: new_free_head,
                        };
                        new_free_head = Some(slot_idx);
                    }
                    None => {
                        meta.state = SlotState::Retired;
                        retired = retired.saturating_add(1);
                    }
                },
                SlotState::Retired => {
                    retired = retired.saturating_add(1);
                }
                SlotState::Vacant { .. } => {
                    meta.state = SlotState::Vacant {
                        next_free: new_free_head,
                    };
                    new_free_head = Some(slot_idx);
                }
            }
        }
        self.free_head = new_free_head;
        self.len = 0;
        self.retired = retired;
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn slot_count(&self) -> usize {
        self.meta.len()
    }

    #[must_use]
    pub fn retired_count(&self) -> usize {
        self.retired
    }

    pub fn iter(&self) -> impl Iterator<Item = (SlotKey<T>, &T)> {
        self.meta
            .iter()
            .zip(self.values.iter())
            .enumerate()
            .filter_map(|(idx, (meta, slot_val))| {
                if meta.state != SlotState::Occupied {
                    return None;
                }
                let index = u32::try_from(idx).ok()?;
                let value = slot_val.as_ref()?;
                Some((SlotKey::from_parts(index, meta.generation), value))
            })
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (SlotKey<T>, &mut T)> {
        self.meta
            .iter()
            .zip(self.values.iter_mut())
            .enumerate()
            .filter_map(|(idx, (meta, slot_val))| {
                if meta.state != SlotState::Occupied {
                    return None;
                }
                let index = u32::try_from(idx).ok()?;
                let value = slot_val.as_mut()?;
                Some((SlotKey::from_parts(index, meta.generation), value))
            })
    }
}

impl<T> Default for SlotMap<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: fmt::Debug> fmt::Debug for SlotMap<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SlotMap")
            .field("len", &self.len)
            .field("slot_count", &self.meta.len())
            .field("retired", &self.retired)
            .finish()
    }
}
