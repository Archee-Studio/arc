use crate::hw::error::HwError;
use crate::hw::profile::HwProfile;

const DEFAULT_MIN_BATCH_LEN: usize = 64;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct DeterministicPool {
    max_workers: usize,
    min_batch_len: usize,
}

impl DeterministicPool {
    #[must_use]
    pub fn new(max_workers: usize) -> Self {
        Self {
            max_workers: max_workers.max(1),
            min_batch_len: DEFAULT_MIN_BATCH_LEN,
        }
    }

    #[must_use]
    pub fn from_profile(profile: &HwProfile) -> Self {
        Self::new(profile.logical_cores)
    }

    #[must_use]
    pub fn with_min_batch_len(mut self, min_batch_len: usize) -> Self {
        self.min_batch_len = min_batch_len.max(1);
        self
    }

    #[must_use]
    pub const fn max_workers(&self) -> usize {
        self.max_workers
    }

    #[must_use]
    pub const fn min_batch_len(&self) -> usize {
        self.min_batch_len
    }

    pub fn par_map_ordered<T, R, F>(&self, items: &[T], map_fn: F) -> Result<Vec<R>, HwError>
    where
        T: Sync,
        R: Send,
        F: Fn(&T) -> R + Sync,
    {
        if items.is_empty() {
            return Ok(Vec::new());
        }
        if cfg!(target_arch = "wasm32")
            || self.max_workers <= 1
            || items.len() < self.min_batch_len
        {
            return Ok(items.iter().map(map_fn).collect());
        }

        let worker_count = self.max_workers.min(items.len());
        let chunk_len = items.len().div_ceil(worker_count);
        let map_ref = &map_fn;

        let chunk_outputs: Result<Vec<Vec<R>>, HwError> = std::thread::scope(|scope| {
            let handles: Vec<_> = items
                .chunks(chunk_len)
                .map(|chunk| scope.spawn(move || chunk.iter().map(map_ref).collect::<Vec<R>>()))
                .collect();

            let mut results = Vec::with_capacity(handles.len());
            for handle in handles {
                let batch = handle.join().map_err(|_err| HwError::ThreadJoinFailed)?;
                results.push(batch);
            }
            Ok(results)
        });

        let mut flat = Vec::with_capacity(items.len());
        for batch in chunk_outputs? {
            flat.extend(batch);
        }
        Ok(flat)
    }

    pub fn par_map_indexed<T, R, F>(&self, items: &[T], map_fn: F) -> Result<Vec<R>, HwError>
    where
        T: Sync,
        R: Send,
        F: Fn(usize, &T) -> R + Sync,
    {
        if items.is_empty() {
            return Ok(Vec::new());
        }
        if cfg!(target_arch = "wasm32")
            || self.max_workers <= 1
            || items.len() < self.min_batch_len
        {
            return Ok(items
                .iter()
                .enumerate()
                .map(|(idx, item)| map_fn(idx, item))
                .collect());
        }

        let worker_count = self.max_workers.min(items.len());
        let chunk_len = items.len().div_ceil(worker_count);
        let map_ref = &map_fn;

        let chunk_outputs: Result<Vec<Vec<R>>, HwError> = std::thread::scope(|scope| {
            let handles: Vec<_> = items
                .chunks(chunk_len)
                .enumerate()
                .map(|(chunk_idx, chunk)| {
                    let base = chunk_idx.saturating_mul(chunk_len);
                    scope.spawn(move || {
                        chunk
                            .iter()
                            .enumerate()
                            .map(|(offset, item)| map_ref(base.saturating_add(offset), item))
                            .collect::<Vec<R>>()
                    })
                })
                .collect();

            let mut results = Vec::with_capacity(handles.len());
            for handle in handles {
                let batch = handle.join().map_err(|_err| HwError::ThreadJoinFailed)?;
                results.push(batch);
            }
            Ok(results)
        });

        let mut flat = Vec::with_capacity(items.len());
        for batch in chunk_outputs? {
            flat.extend(batch);
        }
        Ok(flat)
    }
}

impl Default for DeterministicPool {
    fn default() -> Self {
        Self::from_profile(&HwProfile::detect())
    }
}
