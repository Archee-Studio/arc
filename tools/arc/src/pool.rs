use std::sync::OnceLock;

use rayon::prelude::{IntoParallelIterator as _, ParallelIterator as _};

const MAX_DEFAULT_WORKERS: usize = 8;

pub(crate) fn parse_budget(raw: Option<&str>, available: usize) -> usize {
    let cap = available.max(1);
    raw.and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|&count| count > 0)
        .map_or_else(|| cap.min(MAX_DEFAULT_WORKERS), |count| count.min(cap))
}

pub(crate) fn workers() -> usize {
    let available = std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
    let env_val = std::env::var("ARCHEE_THREADS")
        .ok()
        .or_else(|| std::env::var("RAYON_NUM_THREADS").ok())
        .or_else(|| std::env::var("ARCHEE_CPUS").ok());
    parse_budget(env_val.as_deref(), available)
}

pub fn init() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        let count = workers();
        let _configured = rayon::ThreadPoolBuilder::new()
            .num_threads(count)
            .build_global();
    });
}

pub(crate) fn join<A, B, RA, RB>(a: A, b: B) -> (RA, RB)
where
    A: FnOnce() -> RA + Send,
    B: FnOnce() -> RB + Send,
    RA: Send,
    RB: Send,
{
    init();
    rayon::join(a, b)
}

pub(crate) fn map_lpt<J: Sync, T: Send>(
    jobs: &[J],
    weight: impl Fn(&J) -> usize,
    work: impl Fn(&J) -> T + Sync,
) -> Vec<T> {
    if jobs.len() <= 1 {
        return jobs.iter().map(work).collect();
    }
    init();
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

pub(crate) fn try_map_lpt<J: Sync, T: Send, E: Send>(
    jobs: &[J],
    weight: impl Fn(&J) -> usize,
    work: impl Fn(&J) -> Result<T, E> + Sync,
) -> Result<Vec<T>, E> {
    if jobs.len() <= 1 {
        return jobs.iter().map(work).collect();
    }
    init();
    let mut order: Vec<(usize, usize)> = jobs
        .iter()
        .enumerate()
        .map(|(index, job)| (index, weight(job)))
        .collect();
    order.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let work = &work;
    let mut done: Vec<(usize, T)> = order
        .into_par_iter()
        .filter_map(|(index, _)| jobs.get(index).map(|job| work(job).map(|val| (index, val))))
        .collect::<Result<Vec<_>, E>>()?;
    done.sort_unstable_by_key(|(index, _)| *index);
    Ok(done.into_iter().map(|(_, found)| found).collect())
}

#[cfg(test)]
#[path = "pool.test.rs"]
mod tests;

#[cfg(kani)]
mod proofs {
    use super::parse_budget;

    #[kani::proof]
    fn budget_bounds_never_zero_or_over_cap() {
        let available: usize = kani::any();
        kani::assume(available <= 128);
        let got = parse_budget(None, available);
        assert!(got >= 1);
        assert!(got <= available.max(1));
    }
}
