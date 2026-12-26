use std::sync::OnceLock;

use rayon::prelude::{IntoParallelIterator as _, ParallelIterator as _};

const MAX_DEFAULT_WORKERS: usize = 8;

fn init_pool() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        let available = std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
        let env_val = std::env::var("ARCHEE_THREADS")
            .ok()
            .or_else(|| std::env::var("RAYON_NUM_THREADS").ok())
            .or_else(|| std::env::var("ARCHEE_CPUS").ok());
        let cap = available.max(1);
        let count = env_val
            .as_deref()
            .and_then(|value| value.trim().parse::<usize>().ok())
            .filter(|&n| n > 0)
            .map_or_else(|| cap.min(MAX_DEFAULT_WORKERS), |n| n.min(cap));
        let _configured = rayon::ThreadPoolBuilder::new()
            .num_threads(count)
            .build_global();
    });
}

pub(crate) fn share<J: Sync, T: Send>(jobs: &[J], work: impl Fn(&J) -> T + Sync) -> Vec<T> {
    if jobs.len() <= 1 {
        return jobs.iter().map(work).collect();
    }
    init_pool();
    let work = &work;
    jobs.into_par_iter().map(work).collect()
}

pub(crate) fn share_lpt<J: Sync, T: Send>(
    jobs: &[J],
    weight: impl Fn(&J) -> usize,
    work: impl Fn(&J) -> T + Sync,
) -> Vec<T> {
    if jobs.len() <= 1 {
        return jobs.iter().map(work).collect();
    }
    init_pool();
    let mut order: Vec<(usize, usize)> = jobs
        .iter()
        .enumerate()
        .map(|(index, job)| (index, weight(job)))
        .collect();
    order.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let work = &work;
    let mut done: Vec<(usize, T)> = order
        .into_par_iter()
        .filter_map(|(index, _)| jobs.get(index).map(|job| (index, work(job))))
        .collect();
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, found)| found).collect()
}

#[cfg(test)]
#[path = "share.test.rs"]
mod tests;
