use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use arc_session::{
    DEFAULT_CACHE_REL_PREFIX, SessionError, FsReadsAdapter, HostConfig, MemStore, QueryError,
    Reads, Session, Stage, StoreKey, default_cache_root, host_config_input_key, path_key,
    workspace_key, workspace_key_hex,
};
use arc_sys_fs::{Fs, MemFs};
use arc_sys_hw::{HwProfile, SimdTier};
use arc_sys_io::{Diagnostic, Severity, Span};

#[derive(Clone, Debug)]
struct ParseImpellerStage {
    source_key: StoreKey,
    override_key: StoreKey,
    runs: Arc<AtomicUsize>,
}

impl Stage for ParseImpellerStage {
    const NAME: &'static str = "parse_impeller";
    const VERSION: u64 = 1;

    type Input = String;
    type Output = String;

    fn key(&self, input: &Self::Input) -> StoreKey {
        StoreKey::hash_bytes(input.as_bytes())
    }

    fn encode_output(output: &Self::Output) -> Vec<u8> {
        output.as_bytes().to_vec()
    }

    fn decode_output(bytes: &[u8]) -> Result<Self::Output, QueryError> {
        String::from_utf8(bytes.to_vec())
            .map_err(|err| QueryError::Codec(format!("invalid utf8 output: {err}")))
    }

    fn run<R: Reads>(&self, reads: &mut R, _input: &Self::Input) -> Result<Self::Output, QueryError> {
        let _prev = self.runs.fetch_add(1, Ordering::SeqCst);
        let override_bytes = reads.read_input(&self.override_key)?;
        let raw = if let Some(bytes) = override_bytes {
            bytes
        } else {
            reads
                .read_input(&self.source_key)?
                .ok_or_else(|| QueryError::MissingInput {
                    key: self.source_key.to_hex(),
                })?
        };
        let text = String::from_utf8(raw)
            .map_err(|err| QueryError::Codec(format!("invalid utf8 source: {err}")))?;
        let tokens: Vec<&str> = text.split_whitespace().collect();
        Ok(tokens.join(" "))
    }
}

#[derive(Clone, Debug)]
struct SolveImpellerStage {
    parse: ParseImpellerStage,
    runs: Arc<AtomicUsize>,
}

impl Stage for SolveImpellerStage {
    const NAME: &'static str = "solve_impeller";
    const VERSION: u64 = 1;

    type Input = String;
    type Output = String;

    fn key(&self, input: &Self::Input) -> StoreKey {
        StoreKey::hash_bytes(input.as_bytes())
    }

    fn encode_output(output: &Self::Output) -> Vec<u8> {
        output.as_bytes().to_vec()
    }

    fn decode_output(bytes: &[u8]) -> Result<Self::Output, QueryError> {
        String::from_utf8(bytes.to_vec())
            .map_err(|err| QueryError::Codec(format!("invalid utf8 output: {err}")))
    }

    fn run<R: Reads>(&self, reads: &mut R, input: &Self::Input) -> Result<Self::Output, QueryError> {
        let _prev = self.runs.fetch_add(1, Ordering::SeqCst);
        let parsed = reads.read_stage(&self.parse, input)?;
        Ok(format!("solved:{parsed}"))
    }
}

#[derive(Clone, Debug)]
struct TargetBuildStage {
    runs: Arc<AtomicUsize>,
}

impl Stage for TargetBuildStage {
    const NAME: &'static str = "target_build";
    const VERSION: u64 = 1;

    type Input = String;
    type Output = Vec<u8>;

    fn key(&self, input: &Self::Input) -> StoreKey {
        StoreKey::hash_bytes(input.as_bytes())
    }

    fn encode_output(output: &Self::Output) -> Vec<u8> {
        output.clone()
    }

    fn decode_output(bytes: &[u8]) -> Result<Self::Output, QueryError> {
        Ok(bytes.to_vec())
    }

    fn run<R: Reads>(&self, reads: &mut R, _input: &Self::Input) -> Result<Self::Output, QueryError> {
        let _prev = self.runs.fetch_add(1, Ordering::SeqCst);
        reads
            .read_input(&host_config_input_key())?
            .ok_or_else(|| QueryError::MissingInput {
                key: host_config_input_key().to_hex(),
            })
    }
}

#[test]
fn memfs_session_query_and_red_green_early_cutoff() {
    let run = || -> Result<(String, String, String, usize, usize, u64), SessionError> {
        let cfg = HostConfig::for_workspace_with_home("turbopump", "/home/user")?;
        let hw = HwProfile {
            logical_cores: 4,
            simd_tier: SimdTier::Scalar,
            cache_line_bytes: 64,
        };
        let mut session = Session::with_hw_profile(cfg, MemFs::new(), MemStore::new(), hw)?;

        let source_key = session.write_file("turbopump/impeller.arcl", b"blades = 12\n")?;
        let override_key = session.watch_path("turbopump/override.arcl")?;

        let parse_runs = Arc::new(AtomicUsize::new(0));
        let solve_runs = Arc::new(AtomicUsize::new(0));
        let parse = ParseImpellerStage {
            source_key,
            override_key,
            runs: Arc::clone(&parse_runs),
        };
        let solve = SolveImpellerStage {
            parse,
            runs: Arc::clone(&solve_runs),
        };
        let target = "turbopump/impeller.arcl".to_owned();

        let out1 = session.query(&solve, &target)?;
        let out2 = session.query(&solve, &target)?;

        let _k = session.write_file("turbopump/impeller.arcl", b"  blades   =\t12  \n")?;
        let out3 = session.query(&solve, &target)?;
        Ok((
            out1,
            out2,
            out3,
            parse_runs.load(Ordering::SeqCst),
            solve_runs.load(Ordering::SeqCst),
            session.query_stats().early_cutoffs,
        ))
    };

    let res = run();
    assert!(res.is_ok(), "unexpected error: {res:?}");
    if let Ok((out1, out2, out3, parse_count, solve_count, cutoffs)) = res {
        assert_eq!(out1, "solved:blades = 12");
        assert_eq!(out2, "solved:blades = 12");
        assert_eq!(out3, "solved:blades = 12");
        assert_eq!(parse_count, 2);
        assert_eq!(solve_count, 1);
        assert_eq!(cutoffs, 1);
    }
}

#[test]
fn absent_file_invalidation_when_override_appears_in_memfs() {
    #[derive(Debug)]
    struct Outcome {
        base_out: String,
        overridden: String,
        restored: String,
        trace_before: [u8; 32],
        trace_after: [u8; 32],
        parse_count: usize,
        solve_count: usize,
    }

    let run = || -> Result<Outcome, SessionError> {
        let cfg = HostConfig::for_workspace("turbopump")?;
        let mut session = Session::new(cfg, MemFs::new(), MemStore::new())?;

        let source_key = session.write_file("turbopump/impeller.arcl", b"blades = 12")?;
        let override_key = session.watch_path("turbopump/override.arcl")?;

        let parse_runs = Arc::new(AtomicUsize::new(0));
        let solve_runs = Arc::new(AtomicUsize::new(0));
        let parse = ParseImpellerStage {
            source_key,
            override_key,
            runs: Arc::clone(&parse_runs),
        };
        let solve = SolveImpellerStage {
            parse,
            runs: Arc::clone(&solve_runs),
        };
        let target = "turbopump/impeller.arcl".to_owned();

        let base_out = session.query(&solve, &target)?;
        let trace_before = session.fs_trace_digest()?;

        session
            .fs_mut()
            .write_atomic("turbopump/override.arcl", b"blades = 15")?;

        let overridden = session.query(&solve, &target)?;
        let trace_after = session.fs_trace_digest()?;

        session.fs_mut().remove("turbopump/override.arcl")?;
        let restored = session.query(&solve, &target)?;
        Ok(Outcome {
            base_out,
            overridden,
            restored,
            trace_before,
            trace_after,
            parse_count: parse_runs.load(Ordering::SeqCst),
            solve_count: solve_runs.load(Ordering::SeqCst),
        })
    };

    let res = run();
    assert!(res.is_ok(), "unexpected error: {res:?}");
    if let Ok(out) = res {
        assert_eq!(out.base_out, "solved:blades = 12");
        assert_eq!(out.overridden, "solved:blades = 15");
        assert_eq!(out.restored, "solved:blades = 12");
        assert_ne!(out.trace_before, out.trace_after);
        assert_eq!(out.parse_count, 3);
        assert_eq!(out.solve_count, 3);
    }
}

#[test]
fn host_config_digest_tracks_all_knobs_and_workspace_key_normalizes() {
    let k1 = workspace_key("turbopump/impeller");
    let k2 = workspace_key("turbopump/impeller/");
    let k3 = workspace_key(r"turbopump\impeller\");
    let k4 = workspace_key("avionics/flight_pcb");
    assert_eq!(k1, k2);
    assert_eq!(k1, k3);
    assert_ne!(k1, k4);

    let ws_hex = workspace_key_hex("turbopump/impeller");
    assert_eq!(ws_hex.len(), 64);
    let cache = default_cache_root("/home/user/", "turbopump/impeller");
    assert_eq!(
        cache,
        format!("/home/user/{DEFAULT_CACHE_REL_PREFIX}/{ws_hex}")
    );

    let base_res = HostConfig::for_workspace("turbopump/impeller");
    assert!(base_res.is_ok(), "unexpected error: {base_res:?}");
    if let Ok(base) = base_res {
        assert!(
            base.cache_root
                .starts_with(&format!("~/{DEFAULT_CACHE_REL_PREFIX}/"))
        );
        assert_eq!(base.resolved_cache_root("/home/user"), cache);
        let base_digest = base.config_digest();

        let target_changed = base.clone().with_target_triple("wasm32-unknown-unknown");
        assert_ne!(base_digest, target_changed.config_digest());

        let gpu_changed = base.clone().with_allow_gpu(true);
        assert_ne!(base_digest, gpu_changed.config_digest());

        let workers_changed = base.clone().with_workers(8);
        assert_ne!(base_digest, workers_changed.config_digest());

        let budget_changed = base.clone().with_cache_budget_bytes(1024);
        assert_ne!(base_digest, budget_changed.config_digest());

        let cache_changed = base.clone().with_cache_root("/var/cache/arc/custom");
        assert_ne!(base_digest, cache_changed.config_digest());

        let mut bad = base.clone();
        bad.workers = 0;
        assert!(matches!(bad.validate(), Err(SessionError::ZeroWorkers)));

        let mut bad_budget = base;
        bad_budget.cache_budget_bytes = 0;
        assert!(matches!(
            bad_budget.validate(),
            Err(SessionError::ZeroBudget)
        ));
    }
}

#[test]
fn fs_reads_adapter_tracks_present_and_absent_paths() {
    #[derive(Debug)]
    struct Outcome {
        pcb_key: StoreKey,
        expected_pcb_key: StoreKey,
        present: Option<Vec<u8>>,
        pcb_exists: bool,
        pcb_digest: Option<StoreKey>,
        missing: Option<Vec<u8>>,
        missing_exists: bool,
        missing_dep: Option<Option<StoreKey>>,
        pcb_dep: Option<Option<StoreKey>>,
        trace_count: usize,
        unknown_is_missing: bool,
    }

    let run = || -> Result<Outcome, SessionError> {
        let mut mem = MemFs::new();
        mem.write_atomic("avionics/flight_pcb.arcl", b"layers = 6")?;
        let mut adapter = FsReadsAdapter::from_fs(mem);

        let pcb_key = adapter.register_path("avionics/flight_pcb.arcl")?;
        let expected_pcb_key = path_key("avionics/flight_pcb.arcl")?;
        let missing_key = adapter.register_path("avionics/override.arcl")?;

        let present = adapter.read_input(&pcb_key)?;
        let pcb_exists = adapter.exists(&pcb_key)?;
        let pcb_digest = adapter.input_digest(&pcb_key)?;
        let missing = adapter.read_input(&missing_key)?;
        let missing_exists = adapter.exists(&missing_key)?;
        let missing_dep = adapter.deps().get(&missing_key).copied();
        let pcb_dep = adapter.deps().get(&pcb_key).copied();
        let trace_count = adapter.trace_count()?;
        let unknown = StoreKey::hash_bytes(b"unregistered");
        let unknown_is_missing = matches!(
            adapter.read_input(&unknown),
            Err(QueryError::MissingInput { .. })
        );
        Ok(Outcome {
            pcb_key,
            expected_pcb_key,
            present,
            pcb_exists,
            pcb_digest,
            missing,
            missing_exists,
            missing_dep,
            pcb_dep,
            trace_count,
            unknown_is_missing,
        })
    };

    let res = run();
    assert!(res.is_ok(), "unexpected error: {res:?}");
    if let Ok(out) = res {
        assert_eq!(out.pcb_key, out.expected_pcb_key);
        assert_eq!(out.present, Some(b"layers = 6".to_vec()));
        assert!(out.pcb_exists);
        assert_eq!(out.pcb_digest, Some(StoreKey::hash_bytes(b"layers = 6")));
        assert_eq!(out.missing, None);
        assert!(!out.missing_exists);
        assert_eq!(out.missing_dep, Some(None));
        assert_eq!(out.pcb_dep, Some(Some(StoreKey::hash_bytes(b"layers = 6"))));
        assert!(out.trace_count >= 4);
        assert!(out.unknown_is_missing);
    }
}

#[test]
fn session_config_change_invalidates_target_stage_and_collects_diags() {
    #[derive(Debug)]
    struct Outcome {
        d1: Vec<u8>,
        d2: Vec<u8>,
        d3: Vec<u8>,
        cfg_digest: Vec<u8>,
        next_digest: Vec<u8>,
        same_changed: bool,
        next_changed: bool,
        run_count: usize,
        diag_len: usize,
        warn_count: usize,
        evicted: u64,
    }

    let run = || -> Result<Outcome, SessionError> {
        let cfg = HostConfig::for_workspace("avionics/flight_pcb")?;
        let mut session = Session::new(cfg.clone(), MemFs::new(), MemStore::new())?;

        let runs = Arc::new(AtomicUsize::new(0));
        let stage = TargetBuildStage {
            runs: Arc::clone(&runs),
        };
        let input = "avionics/flight_pcb.arcl".to_owned();

        let d1 = session.query(&stage, &input)?;
        let same_changed = session.set_config(cfg.clone())?;
        let d2 = session.query(&stage, &input)?;

        let next_cfg = cfg
            .clone()
            .with_target_triple("aarch64-apple-darwin")
            .with_allow_gpu(true);
        let next_changed = session.set_config(next_cfg.clone())?;
        let d3 = session.query(&stage, &input)?;

        session.emit_diag(
            Diagnostic::new(Severity::Warning, "DRV001", "override file absent")
                .with_span(Span::new("avionics/flight_pcb.arcl", 0, 10, 1, 1)),
        );
        let pruned = session.prune_cache()?;
        Ok(Outcome {
            d1,
            d2,
            d3,
            cfg_digest: cfg.config_digest().to_vec(),
            next_digest: next_cfg.config_digest().to_vec(),
            same_changed,
            next_changed,
            run_count: runs.load(Ordering::SeqCst),
            diag_len: session.diags().len(),
            warn_count: session.diags().warning_count(),
            evicted: pruned.evicted_entries,
        })
    };

    let res = run();
    assert!(res.is_ok(), "unexpected error: {res:?}");
    if let Ok(out) = res {
        assert_eq!(out.d1, out.cfg_digest);
        assert!(!out.same_changed);
        assert_eq!(out.d2, out.d1);
        assert!(out.next_changed);
        assert_eq!(out.d3, out.next_digest);
        assert_ne!(out.d3, out.d1);
        assert_eq!(out.run_count, 2);
        assert_eq!(out.diag_len, 1);
        assert_eq!(out.warn_count, 1);
        assert_eq!(out.evicted, 0);
    }
}
