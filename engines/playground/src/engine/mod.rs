pub(crate) mod check;
pub(crate) mod override_val;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use arc_compiler::syntax::parse;

use crate::engine::check::{
    CheckProblem, CheckReport, evaluate_invariants, evaluate_rules, run_full_geometry_checks,
};
use crate::engine::override_val::apply_param_overrides;
use crate::error::PlaygroundError;
use crate::knobs::{MachineKnobSpec, resolve_contained_path, validate_values};
use crate::server::queue::{Lane, PriorityQueue};
use crate::scene::build_glb_from_file;
use crate::scene::paper::encode_model_glb;

const CACHE_CAP: usize = 128;
const EDGE_SAMPLES: usize = 25;

#[derive(Debug, Clone)]
struct CachedSource {
    stamp: u128,
    text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct CacheKey {
    id: String,
    stamp: u128,
    full: bool,
    quantized: Vec<(String, u64)>,
}

#[derive(Debug)]
struct LruMap<V> {
    tick: u64,
    entries: BTreeMap<CacheKey, (u64, V)>,
}

impl<V: Clone> LruMap<V> {
    fn new() -> Self {
        Self {
            tick: 0,
            entries: BTreeMap::new(),
        }
    }

    fn get(&mut self, key: &CacheKey) -> Option<V> {
        self.tick = self.tick.wrapping_add(1);
        let next_tick = self.tick;
        if let Some((last_used, val)) = self.entries.get_mut(key) {
            *last_used = next_tick;
            return Some(val.clone());
        }
        None
    }

    fn insert(&mut self, key: CacheKey, value: V) {
        self.tick = self.tick.wrapping_add(1);
        let next_tick = self.tick;
        if self.entries.len() >= CACHE_CAP && !self.entries.contains_key(&key) {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, (used, _))| *used)
                .map(|(k, _)| k.clone());
            if let Some(old_key) = oldest {
                let _ = self.entries.remove(&old_key);
            }
        }
        let _ = self.entries.insert(key, (next_tick, value));
    }
}

#[derive(Debug)]
pub struct PlaygroundEngine {
    root_dir: PathBuf,
    sources: Mutex<BTreeMap<PathBuf, CachedSource>>,
    glb_cache: Mutex<LruMap<Vec<u8>>>,
    check_cache: Mutex<LruMap<CheckReport>>,
    sweep_epoch: AtomicU64,
}

impl PlaygroundEngine {
    #[must_use]
    pub fn new(root_dir: PathBuf) -> Self {
        Self {
            root_dir,
            sources: Mutex::new(BTreeMap::new()),
            glb_cache: Mutex::new(LruMap::new()),
            check_cache: Mutex::new(LruMap::new()),
            sweep_epoch: AtomicU64::new(0),
        }
    }

    pub fn bump_sweep_epoch(&self) -> u64 {
        self.sweep_epoch
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1)
    }

    #[must_use]
    pub fn current_sweep_epoch(&self) -> u64 {
        self.sweep_epoch.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn apply_param_overrides(
        source: &str,
        spec: &MachineKnobSpec,
        values: &BTreeMap<String, f64>,
    ) -> String {
        apply_param_overrides(source, spec, values)
    }

    pub fn check_fast(
        &self,
        spec: &MachineKnobSpec,
        values: &BTreeMap<String, f64>,
    ) -> Result<CheckReport, PlaygroundError> {
        self.check(spec, values, false)
    }

    pub fn check(
        &self,
        spec: &MachineKnobSpec,
        values: &BTreeMap<String, f64>,
        full: bool,
    ) -> Result<CheckReport, PlaygroundError> {
        let normalized = validate_values(spec, values)?;
        let mut problems = evaluate_rules(spec, &normalized);

        let Some(ref rel_file) = spec.file else {
            return Ok(CheckReport {
                pass: problems.is_empty(),
                problems,
                stress: BTreeMap::new(),
            });
        };

        let (stamp, raw_source, file_path) = self.load_source(rel_file)?;
        let key = CacheKey {
            id: spec.id.clone(),
            stamp,
            full,
            quantized: quantize_values(&normalized),
        };
        if let Some(cached) = self
            .check_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&key)
        {
            return Ok(cached);
        }

        let patched = apply_param_overrides(&raw_source, spec, &normalized);
        let parsed = parse(&patched);
        if !parsed.errors.is_empty() {
            for err in parsed.errors.iter().take(6) {
                let (line, _) = err.span.line_col(&patched);
                problems.push(CheckProblem {
                    at: format!("{}.line_{line}", spec.id),
                    cause: "compile".to_owned(),
                    message: err.message.clone(),
                });
            }
            let report = CheckReport {
                pass: false,
                problems,
                stress: BTreeMap::new(),
            };
            self.check_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(key, report.clone());
            return Ok(report);
        }

        evaluate_invariants(&parsed.file, &mut problems);

        let stress = if full {
            let file_label = file_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(rel_file.as_str());
            run_full_geometry_checks(&spec.id, file_label, &patched, &parsed.file, &mut problems)?
        } else {
            BTreeMap::new()
        };

        let report = CheckReport {
            pass: problems.is_empty(),
            problems,
            stress,
        };
        self.check_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, report.clone());
        Ok(report)
    }

    pub fn build_glb(
        &self,
        spec: &MachineKnobSpec,
        values: &BTreeMap<String, f64>,
    ) -> Result<Vec<u8>, PlaygroundError> {
        let normalized = validate_values(spec, values)?;
        if let Some(ref rel_glb) = spec.glb {
            let path = resolve_contained_path(&self.root_dir, rel_glb)?;
            return Ok(fs::read(path)?);
        }
        let Some(ref rel_file) = spec.file else {
            return Err(PlaygroundError::NotFound(format!(
                "machine `{}` has neither file nor glb",
                spec.id
            )));
        };
        let (stamp, raw_source, file_path) = self.load_source(rel_file)?;
        let key = CacheKey {
            id: spec.id.clone(),
            stamp,
            full: false,
            quantized: quantize_values(&normalized),
        };
        if let Some(cached) = self
            .glb_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&key)
        {
            return Ok(cached);
        }
        let patched = apply_param_overrides(&raw_source, spec, &normalized);
        let bytes = if arc_paper::drawable(&patched) {
            self.build_paper_glb(&file_path, &patched)?
        } else {
            let parsed = parse(&patched);
            if !parsed.errors.is_empty() {
                let msg = parsed
                    .errors
                    .first()
                    .map_or_else(|| "parse failed".to_owned(), |e| e.message.clone());
                return Err(PlaygroundError::Compile(msg));
            }
            let file_label = file_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(rel_file.as_str());
            build_glb_from_file(&spec.id, file_label, &patched, &parsed.file)?
        };
        self.glb_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, bytes.clone());
        Ok(bytes)
    }

    fn build_paper_glb(
        &self,
        target_path: &Path,
        patched: &str,
    ) -> Result<Vec<u8>, PlaygroundError> {
        let canon_target = fs::canonicalize(target_path)?;
        let target_abs_str = canon_target.to_string_lossy().replace('\\', "/");
        let canon_root = fs::canonicalize(&self.root_dir).ok();
        let canon_parent = canon_target.parent().and_then(|p| fs::canonicalize(p).ok());
        let reader = |req: &str| -> Option<String> {
            if req.is_empty() || req.contains('\0') {
                return None;
            }
            let norm_req = req.replace('\\', "/");
            if norm_req == target_abs_str {
                return Some(patched.to_owned());
            }
            let req_path = Path::new(req);
            let resolved = if req_path.is_absolute() {
                let canon = fs::canonicalize(req_path).ok()?;
                let in_root = canon_root.as_ref().is_some_and(|r| canon.starts_with(r));
                let in_parent = canon_parent.as_ref().is_some_and(|p| canon.starts_with(p));
                if !in_root && !in_parent {
                    return None;
                }
                canon
            } else if let Ok(p) = resolve_contained_path(&self.root_dir, &norm_req) {
                p
            } else if let Some(ref parent) = canon_parent
                && let Ok(p) = resolve_contained_path(parent, &norm_req)
            {
                p
            } else {
                return None;
            };
            if resolved == canon_target {
                return Some(patched.to_owned());
            }
            fs::read_to_string(resolved).ok()
        };
        let model = arc_paper::model(&target_abs_str, &reader)
            .map_err(|err| PlaygroundError::Compile(err.to_string()))?;
        encode_model_glb(&model)
    }

    pub fn sweep_edges(
        &self,
        spec: &MachineKnobSpec,
        values: &BTreeMap<String, f64>,
    ) -> Result<BTreeMap<String, Vec<bool>>, PlaygroundError> {
        let epoch = self.bump_sweep_epoch();
        self.sweep_edges_inner(spec, values, epoch, None)
    }

    pub(crate) fn sweep_edges_with_queue(
        &self,
        spec: &MachineKnobSpec,
        values: &BTreeMap<String, f64>,
        epoch: u64,
        queue: &PriorityQueue,
    ) -> Result<BTreeMap<String, Vec<bool>>, PlaygroundError> {
        self.sweep_edges_inner(spec, values, epoch, Some(queue))
    }

    fn sweep_edges_inner(
        &self,
        spec: &MachineKnobSpec,
        values: &BTreeMap<String, f64>,
        epoch: u64,
        queue: Option<&PriorityQueue>,
    ) -> Result<BTreeMap<String, Vec<bool>>, PlaygroundError> {
        let base = validate_values(spec, values)?;
        let mut out = BTreeMap::new();
        let denom = f64::from(u32::try_from(EDGE_SAMPLES.saturating_sub(1)).unwrap_or(24));
        for knob in &spec.knobs {
            let mut row = Vec::with_capacity(EDGE_SAMPLES);
            for idx in 0..EDGE_SAMPLES {
                if self.sweep_epoch.load(Ordering::Acquire) != epoch {
                    return Ok(BTreeMap::new());
                }
                let t = f64::from(u32::try_from(idx).unwrap_or(0)) / denom;
                let probe_val = (knob.from + (knob.to - knob.from) * t).clamp(knob.from, knob.to);
                let mut probe = base.clone();
                let _ = probe.insert(knob.input.clone(), probe_val);
                let _guard = queue.map(|q| q.acquire(Lane::Slow));
                if self.sweep_epoch.load(Ordering::Acquire) != epoch {
                    return Ok(BTreeMap::new());
                }
                let rep = self.check(spec, &probe, false)?;
                row.push(rep.pass);
            }
            let _ = out.insert(knob.input.clone(), row);
        }
        Ok(out)
    }

    fn load_source(&self, rel_file: &str) -> Result<(u128, String, PathBuf), PlaygroundError> {
        let path = resolve_contained_path(&self.root_dir, rel_file)?;
        let stamp = file_stamp(&path)?;
        {
            let guard = self
                .sources
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(cached) = guard.get(&path)
                && cached.stamp == stamp
            {
                return Ok((stamp, cached.text.clone(), path));
            }
        }
        let text = fs::read_to_string(&path)?;
        let mut guard = self
            .sources
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = guard.insert(
            path.clone(),
            CachedSource {
                stamp,
                text: text.clone(),
            },
        );
        Ok((stamp, text, path))
    }
}

fn quantize_values(values: &BTreeMap<String, f64>) -> Vec<(String, u64)> {
    values
        .iter()
        .map(|(k, v)| {
            let clean = if *v == 0.0 { 0.0_f64 } else { *v };
            (k.clone(), clean.to_bits())
        })
        .collect()
}

fn file_stamp(path: &Path) -> Result<u128, PlaygroundError> {
    let meta = fs::metadata(path)?;
    let modified = meta
        .modified()
        .unwrap_or(SystemTime::UNIX_EPOCH)
        .duration_since(UNIX_EPOCH)
        .map_or(0_u128, |d| d.as_nanos());
    let len = u128::from(meta.len());
    Ok(modified ^ len.rotate_left(17))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::quantize_values;

    #[test]
    fn quantize_values_distinguishes_sub_millimeter_and_large_values() {
        let a = quantize_values(&BTreeMap::from([("t".to_owned(), 0.0001)]));
        let b = quantize_values(&BTreeMap::from([("t".to_owned(), 0.0004)]));
        assert_ne!(a, b);
        let c = quantize_values(&BTreeMap::from([("f".to_owned(), 1e16)]));
        let d = quantize_values(&BTreeMap::from([("f".to_owned(), 2e16)]));
        assert_ne!(c, d);
        let z_pos = quantize_values(&BTreeMap::from([("z".to_owned(), 0.0)]));
        let z_neg = quantize_values(&BTreeMap::from([("z".to_owned(), -0.0)]));
        assert_eq!(z_pos, z_neg);
    }
}
