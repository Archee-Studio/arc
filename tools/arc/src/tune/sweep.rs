use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};

use arc_design::{Ask, Design, Library, PartMemo, Spot, attempt_with_memo};
use arc_solid::{Body, Leaf, Pose, Shape, V3};
use arc_syntax::Lines as _;
use arc_syntax::Unit;
use rayon::prelude::{
    IndexedParallelIterator as _, IntoParallelIterator as _, ParallelIterator as _,
};
use serde::Serialize;

use crate::body::clash::{broadphase, declared, excused, met};
use crate::body::mate::Threads;
use crate::folder::find::{self, Broken};
use crate::tune::params::{
    RawTerm, display_unit, format_quantity, load as load_params, parse_term, resolve_spot,
    resolve_term, study,
};

const ALLOWED: f64 = 0.05;
const MAX_POSES: u32 = 10_000;

struct SweepSpec {
    param: String,
    start: RawTerm,
    end: RawTerm,
    step: RawTerm,
}

#[derive(Serialize)]
pub(crate) struct ClashPair {
    pub(crate) a: String,
    pub(crate) b: String,
    pub(crate) at: [f64; 3],
}

#[derive(Serialize)]
pub(crate) struct PoseResult {
    pub(crate) value: f64,
    pub(crate) display: String,
    pub(crate) clashes: Vec<ClashPair>,
    pub(crate) failed_checks: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Verdict {
    Sampled,
    Violated,
    Unknown,
}

#[derive(Serialize)]
struct Witness {
    value: f64,
    display: String,
    clashes: Vec<ClashPair>,
    failed_checks: Vec<String>,
}

#[derive(Serialize)]
struct SweepReport {
    pass: bool,
    verdict: Verdict,
    param: String,
    poses_checked: usize,
    failing_poses: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    witness: Option<Witness>,
    poses: Vec<PoseResult>,
}

fn parse_spec(spec: &str) -> Result<SweepSpec, String> {
    let usage = "expected `param=start..end:step`, such as `angle=0deg..360deg:15deg`\n";
    let (param, rest) = spec
        .split_once('=')
        .ok_or_else(|| format!("invalid sweep `{spec}`: {usage}"))?;
    let param = param.trim();
    if param.is_empty() {
        return Err(format!(
            "invalid sweep `{spec}`: empty parameter name; {usage}"
        ));
    }
    let (bounds, step_text) = rest
        .split_once(':')
        .ok_or_else(|| format!("invalid sweep `{spec}`: missing `:step`; {usage}"))?;
    let (start_text, end_text) = bounds
        .split_once("..")
        .ok_or_else(|| format!("invalid sweep `{spec}`: missing `..`; {usage}"))?;
    Ok(SweepSpec {
        param: param.to_owned(),
        start: parse_term(start_text)?,
        end: parse_term(end_text)?,
        step: parse_term(step_text)?,
    })
}

fn pose_count(start: f64, end: f64, step: f64) -> Result<u32, String> {
    if !step.is_finite() || step <= 0.0 {
        return Err("sweep step must be a positive finite number\n".to_owned());
    }
    if end < start {
        return Err("sweep end must be greater than or equal to start\n".to_owned());
    }
    let raw = ((end - start) / step + 1e-9).floor();
    if !raw.is_finite() || raw < 0.0 || raw > f64::from(MAX_POSES) {
        return Err(format!(
            "sweep exceeds {MAX_POSES} poses; use a larger step\n"
        ));
    }
    let mut count = 0_u32;
    while f64::from(count) < raw {
        count += 1;
    }
    Ok(count)
}

type PairKey = ([u8; 16], [u8; 16], [u8; 8]);

#[derive(Default)]
struct ClashCache {
    pairs: RwLock<HashMap<PairKey, Option<V3>>>,
}

fn hash_f64(hasher: &mut blake3::Hasher, value: f64) {
    let bits = if value == 0.0 {
        0.0_f64.to_bits()
    } else {
        value.to_bits()
    };
    hasher.update(&bits.to_le_bytes());
}

fn hash_v3(hasher: &mut blake3::Hasher, v: V3) {
    hash_f64(hasher, v.x);
    hash_f64(hasher, v.y);
    hash_f64(hasher, v.z);
}

fn hash_pose(hasher: &mut blake3::Hasher, p: &Pose) {
    hash_v3(hasher, p.at);
    hash_v3(hasher, p.x);
    hash_v3(hasher, p.y);
    hash_v3(hasher, p.z);
}

fn hash_shape(hasher: &mut blake3::Hasher, shape: &Shape) {
    match shape {
        Shape::Extrude { outline, length } => {
            hasher.update(&[0]);
            hash_f64(hasher, *length);
            for v in &outline.vertices {
                hash_f64(hasher, v.x);
                hash_f64(hasher, v.y);
                hash_f64(hasher, v.bulge);
            }
        }
        Shape::Turn { outline, sweep } => {
            hasher.update(&[1]);
            hash_f64(hasher, *sweep);
            for v in &outline.vertices {
                hash_f64(hasher, v.x);
                hash_f64(hasher, v.y);
                hash_f64(hasher, v.bulge);
            }
        }
    }
}

fn hash_leaf(hasher: &mut blake3::Hasher, leaf: &Leaf) {
    hasher.update(&[u8::from(leaf.cut), u8::from(leaf.fill)]);
    let path_len = u64::try_from(leaf.path.len()).unwrap_or(u64::MAX);
    hasher.update(&path_len.to_le_bytes());
    hasher.update(leaf.path.as_bytes());
    hash_pose(hasher, &leaf.pose);
    hash_shape(hasher, &leaf.shape);
    let len = u64::try_from(leaf.trims.len()).unwrap_or(u64::MAX);
    hasher.update(&len.to_le_bytes());
    for trim in &leaf.trims {
        hash_leaf(hasher, trim);
    }
}

fn body_digest(body: &Body) -> [u8; 16] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(body.path.as_bytes());
    hasher.update(&[0xFF]);
    for leaf in &body.leaves {
        hash_leaf(&mut hasher, leaf);
    }
    let full = hasher.finalize();
    let mut out = [0_u8; 16];
    out.copy_from_slice(full.as_bytes().get(..16).unwrap_or(&[0; 16]));
    out
}

impl ClashCache {
    fn met(&self, key: PairKey, a: &Body, b: &Body, threads: &Threads) -> Option<V3> {
        if let Some(&hit) = self
            .pairs
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
        {
            return hit;
        }
        let result = met(a, b, threads);
        self.pairs
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, result);
        result
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PairExec {
    Serial,
    Parallel,
}

fn pose_clashes_cached(
    design: &Design,
    bodies: &[Body],
    cache: Option<&ClashCache>,
    exec: PairExec,
) -> Vec<ClashPair> {
    let threads = Threads::of(design);
    let thread_tag = if cache.is_some() {
        threads.digest()
    } else {
        [0; 8]
    };
    let mut pairs = broadphase(bodies, ALLOWED);
    pairs.sort_unstable();
    let digests: Vec<[u8; 16]> = if cache.is_some() {
        bodies.iter().map(body_digest).collect()
    } else {
        Vec::new()
    };
    let check_pair = |(ai, bi): &(usize, usize)| -> Option<ClashPair> {
        let (a, b) = (bodies.get(*ai)?, bodies.get(*bi)?);
        if declared(design, &a.path, &b.path) {
            return None;
        }
        let found = if let (Some(cache), Some(&da), Some(&db)) =
            (cache, digests.get(*ai), digests.get(*bi))
        {
            cache.met((da, db, thread_tag), a, b, &threads)
        } else {
            met(a, b, &threads)
        };
        let at = found?;
        if excused(a, b, &design.meets, &threads) {
            return None;
        }
        Some(ClashPair {
            a: a.path.clone(),
            b: b.path.clone(),
            at: [at.x, at.y, at.z],
        })
    };
    if exec == PairExec::Parallel && pairs.len() > 1 {
        let weight = |(ai, bi): &(usize, usize)| {
            let la = bodies.get(*ai).map_or(1, |body| body.leaves.len().max(1));
            let lb = bodies.get(*bi).map_or(1, |body| body.leaves.len().max(1));
            la.saturating_mul(lb)
        };
        return crate::pool::map_lpt(&pairs, weight, check_pair)
            .into_iter()
            .flatten()
            .collect();
    }
    pairs.iter().filter_map(check_pair).collect()
}

#[cfg(test)]
fn pose_clashes(design: &Design, bodies: &[Body]) -> Vec<ClashPair> {
    pose_clashes_cached(design, bodies, None, PairExec::Serial)
}

fn format_text(report: &SweepReport) -> String {
    let mut out = String::new();
    for pose in &report.poses {
        if pose.clashes.is_empty() && pose.failed_checks.is_empty() {
            continue;
        }
        let mut reasons: Vec<String> = pose
            .clashes
            .iter()
            .map(|clash| format!("clash {} and {}", clash.a, clash.b))
            .collect();
        reasons.extend(
            pose.failed_checks
                .iter()
                .map(|check| format!("check failed: {check}")),
        );
        out.line(format_args!(
            "fail at {} = {}: {}",
            report.param,
            pose.display,
            reasons.join("; ")
        ));
    }
    let word = if report.pass { "pass" } else { "fail" };
    out.line(format_args!(
        "{word}: {} poses checked, {} failing ({})",
        report.poses_checked, report.failing_poses, report.param
    ));
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Text,
    Json,
}

struct SweepCtx<'a> {
    library: &'a Library,
    part: Option<&'a str>,
    base_swaps: &'a [(Spot, f64)],
    spot: Spot,
    unit: Option<&'a Unit>,
    cache: Option<&'a ClashCache>,
}

fn eval_pose(
    ctx: &SweepCtx<'_>,
    value: f64,
    memo: &mut PartMemo,
    exec: PairExec,
) -> Result<PoseResult, Broken> {
    let mut swaps = ctx.base_swaps.to_vec();
    if let Some((_, slot)) = swaps.iter_mut().find(|(known, _)| *known == ctx.spot) {
        *slot = value;
    } else {
        swaps.push((ctx.spot, value));
    }
    let ask = Ask {
        swaps,
        study: false,
        light: false,
        hints: &crate::engine::ENGINE_HINTS,
    };
    let (design, bodies) =
        attempt_with_memo(ctx.library, ctx.part, &ask, memo).map_err(Broken::Text)?;
    let clashes = pose_clashes_cached(&design, &bodies, ctx.cache, exec);
    let failed_checks: Vec<String> = design
        .checks
        .iter()
        .filter(|check| !check.pass)
        .map(|check| format!("{}: {}", check.path, check.test))
        .collect();
    let display = format_quantity(value, ctx.unit);
    Ok(PoseResult {
        value,
        display,
        clashes,
        failed_checks,
    })
}

pub(crate) fn run(
    file: &str,
    part: Option<&str>,
    spec_text: &str,
    params: Option<&str>,
    mode: Mode,
) -> Result<(String, bool), Broken> {
    let spec = parse_spec(spec_text)?;
    let library = find::load(file)?;
    let base_swaps = match params {
        Some(source) => load_params(&library, part, source)?,
        None => Vec::new(),
    };
    let found = study(&library, part)?;
    let (spot, dims) = resolve_spot(&found, &spec.param)?;
    let fallback = spec
        .start
        .unit
        .as_ref()
        .or(spec.end.unit.as_ref())
        .or(spec.step.unit.as_ref());
    let start = resolve_term(&spec.start, fallback, &spec.param, dims)?;
    let end = resolve_term(&spec.end, fallback, &spec.param, dims)?;
    let step = resolve_term(&spec.step, fallback, &spec.param, dims)?;
    let count = pose_count(start, end, step)?;
    let unit = fallback.cloned().or_else(|| display_unit(&found, spot));
    let total = usize::try_from(count).unwrap_or(0).saturating_add(1);
    let workers = crate::pool::workers();
    let clash_cache = ClashCache::default();
    let ctx = SweepCtx {
        library: &library,
        part,
        base_swaps: &base_swaps,
        spot,
        unit: unit.as_ref(),
        cache: (total >= 2).then_some(&clash_cache),
    };
    let poses: Vec<PoseResult> = if workers <= 1 || total < 4 {
        let exec = if workers > 1 {
            PairExec::Parallel
        } else {
            PairExec::Serial
        };
        let mut memo = PartMemo::new();
        let mut out = Vec::with_capacity(total);
        for index in 0..=count {
            let value = f64::from(index).mul_add(step, start).min(end);
            out.push(eval_pose(&ctx, value, &mut memo, exec)?);
        }
        out
    } else {
        crate::pool::init();
        let mut seed_memo = PartMemo::new();
        let first_val = start.min(end);
        let first_pose = eval_pose(&ctx, first_val, &mut seed_memo, PairExec::Parallel)?;
        let seed_ref = &seed_memo;
        let ctx_ref = &ctx;
        let mut keyed: Vec<(u32, PoseResult)> = (1..total)
            .into_par_iter()
            .with_max_len(1)
            .map_init(
                || seed_ref.clone(),
                |memo, idx| {
                    let index = u32::try_from(idx).unwrap_or(0);
                    let value = f64::from(index).mul_add(step, start).min(end);
                    let pose = eval_pose(ctx_ref, value, memo, PairExec::Serial)?;
                    Ok((index, pose))
                },
            )
            .collect::<Result<Vec<_>, Broken>>()?;
        keyed.push((0, first_pose));
        keyed.sort_unstable_by_key(|(idx, _)| *idx);
        keyed.into_iter().map(|(_, pose)| pose).collect()
    };
    let failing_poses = poses
        .iter()
        .filter(|pose| !pose.clashes.is_empty() || !pose.failed_checks.is_empty())
        .count();
    let verdict = if poses.is_empty() {
        Verdict::Unknown
    } else if failing_poses > 0 {
        Verdict::Violated
    } else {
        Verdict::Sampled
    };
    let witness = poses
        .iter()
        .find(|pose| !pose.clashes.is_empty() || !pose.failed_checks.is_empty())
        .map(|pose| Witness {
            value: pose.value,
            display: pose.display.clone(),
            clashes: pose
                .clashes
                .iter()
                .map(|clash| ClashPair {
                    a: clash.a.clone(),
                    b: clash.b.clone(),
                    at: clash.at,
                })
                .collect(),
            failed_checks: pose.failed_checks.clone(),
        });
    let report = SweepReport {
        pass: failing_poses == 0,
        verdict,
        param: spec.param,
        poses_checked: poses.len(),
        failing_poses,
        witness,
        poses,
    };
    let text = if mode == Mode::Json {
        serde_json::to_string_pretty(&report)
            .map(|text| format!("{text}\n"))
            .map_err(|err| format!("{err}\n"))?
    } else {
        format_text(&report)
    };
    Ok((text, report.pass))
}

#[cfg(test)]
#[path = "sweep.test.rs"]
mod tests;
