use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use arc_session::{
    CacheKeyBuilder, DepSet, MemStore, QueryDb, QueryError, Reads, Stage, StoreKey,
};

fn key_for_name(name: &str) -> StoreKey {
    let mut b = CacheKeyBuilder::new("arc.query.test.input.0.1.0");
    b.put_str(name);
    b.finish()
}

fn strip_ws_and_doc_comments(src: &str) -> String {
    let mut tokens = Vec::new();
    for line in src.lines() {
        let code = line.split("--").next().unwrap_or_default();
        for tok in code.split_whitespace() {
            tokens.push(tok);
        }
    }
    tokens.join(" ")
}

#[derive(Clone, Debug)]
struct ParseStage {
    runs: Arc<AtomicU64>,
    override_key: StoreKey,
}

impl Stage for ParseStage {
    const NAME: &'static str = "parse";
    const VERSION: u64 = 1;
    type Input = StoreKey;
    type Output = String;

    fn key(&self, input: &Self::Input) -> StoreKey {
        let mut b = CacheKeyBuilder::new("arc.test.parse.0.1.0");
        b.put_digest(input);
        b.finish()
    }

    fn encode_output(output: &Self::Output) -> Vec<u8> {
        output.as_bytes().to_vec()
    }

    fn decode_output(bytes: &[u8]) -> Result<Self::Output, QueryError> {
        String::from_utf8(bytes.to_vec())
            .map_err(|err| QueryError::Codec(format!("utf8 error: {err}")))
    }

    fn run<R: Reads>(&self, reads: &mut R, input: &Self::Input) -> Result<Self::Output, QueryError> {
        self.runs.fetch_add(1, Ordering::Relaxed);
        let raw = reads
            .read_input(input)?
            .ok_or_else(|| QueryError::MissingInput {
                key: input.to_hex(),
            })?;
        let text = String::from_utf8(raw)
            .map_err(|err| QueryError::Codec(format!("utf8 input: {err}")))?;
        let mut normalized = strip_ws_and_doc_comments(&text);
        if let Some(ov) = reads.read_input(&self.override_key)? {
            let ov_text = String::from_utf8(ov)
                .map_err(|err| QueryError::Codec(format!("utf8 override: {err}")))?;
            normalized.push(' ');
            normalized.push_str(&strip_ws_and_doc_comments(&ov_text));
        }
        Ok(normalized)
    }
}

#[derive(Clone, Debug)]
struct CheckStage {
    parse: ParseStage,
    runs: Arc<AtomicU64>,
}

impl Stage for CheckStage {
    const NAME: &'static str = "check";
    const VERSION: u64 = 1;
    type Input = StoreKey;
    type Output = String;

    fn key(&self, input: &Self::Input) -> StoreKey {
        let mut b = CacheKeyBuilder::new("arc.test.check.0.1.0");
        b.put_digest(input);
        b.finish()
    }

    fn encode_output(output: &Self::Output) -> Vec<u8> {
        output.as_bytes().to_vec()
    }

    fn decode_output(bytes: &[u8]) -> Result<Self::Output, QueryError> {
        String::from_utf8(bytes.to_vec())
            .map_err(|err| QueryError::Codec(format!("utf8 check: {err}")))
    }

    fn run<R: Reads>(&self, reads: &mut R, input: &Self::Input) -> Result<Self::Output, QueryError> {
        self.runs.fetch_add(1, Ordering::Relaxed);
        let ast = reads.read_stage(&self.parse, input)?;
        Ok(format!("checked:{ast}"))
    }
}

#[derive(Clone, Debug)]
struct LinkStage {
    check: CheckStage,
    runs: Arc<AtomicU64>,
}

impl Stage for LinkStage {
    const NAME: &'static str = "link";
    const VERSION: u64 = 1;
    type Input = StoreKey;
    type Output = String;

    fn key(&self, input: &Self::Input) -> StoreKey {
        let mut b = CacheKeyBuilder::new("arc.test.link.0.1.0");
        b.put_digest(input);
        b.finish()
    }

    fn encode_output(output: &Self::Output) -> Vec<u8> {
        output.as_bytes().to_vec()
    }

    fn decode_output(bytes: &[u8]) -> Result<Self::Output, QueryError> {
        String::from_utf8(bytes.to_vec())
            .map_err(|err| QueryError::Codec(format!("utf8 link: {err}")))
    }

    fn run<R: Reads>(&self, reads: &mut R, input: &Self::Input) -> Result<Self::Output, QueryError> {
        self.runs.fetch_add(1, Ordering::Relaxed);
        let checked = reads.read_stage(&self.check, input)?;
        Ok(format!("linked:{checked}"))
    }
}

#[test]
fn whitespace_and_comment_edits_cut_off_downstream_stages() {
    let parse_runs = Arc::new(AtomicU64::new(0));
    let check_runs = Arc::new(AtomicU64::new(0));
    let link_runs = Arc::new(AtomicU64::new(0));

    let src_key = key_for_name("turbopump.arcl");
    let override_key = key_for_name("turbopump.override.arcl");

    let parse = ParseStage {
        runs: Arc::clone(&parse_runs),
        override_key,
    };
    let check = CheckStage {
        parse: parse.clone(),
        runs: Arc::clone(&check_runs),
    };
    let link = LinkStage {
        check: check.clone(),
        runs: Arc::clone(&link_runs),
    };

    let mut db = QueryDb::new(MemStore::new());
    db.set_input(src_key, b"let tip_limit = 450\n".to_vec());

    let out1 = db.query(&link, &src_key);
    assert_eq!(
        out1.ok().as_deref(),
        Some("linked:checked:let tip_limit = 450")
    );
    assert_eq!(parse_runs.load(Ordering::Relaxed), 1);
    assert_eq!(check_runs.load(Ordering::Relaxed), 1);
    assert_eq!(link_runs.load(Ordering::Relaxed), 1);
    assert_eq!(db.stats().misses, 3);
    assert_eq!(db.stats().hits, 0);
    assert_eq!(db.stats().early_cutoffs, 0);

    let parse_node = QueryDb::<MemStore>::node_key(&parse, &src_key);
    let recorded_deps = db.deps_of(&parse_node);
    assert!(matches!(recorded_deps, Some(d) if d.get(&override_key) == Some(&None)));

    db.reset_stats();
    db.set_input(
        src_key,
        b"   let   tip_limit = 450  -- formatting only\n".to_vec(),
    );

    let out2 = db.query(&link, &src_key);
    assert_eq!(
        out2.ok().as_deref(),
        Some("linked:checked:let tip_limit = 450")
    );
    assert_eq!(parse_runs.load(Ordering::Relaxed), 2);
    assert_eq!(check_runs.load(Ordering::Relaxed), 1);
    assert_eq!(link_runs.load(Ordering::Relaxed), 1);
    assert_eq!(db.stats().misses, 1);
    assert_eq!(db.stats().early_cutoffs, 1);
    assert_eq!(db.stats().hits, 2);

    db.reset_stats();
    db.set_input(override_key, b"let margin = 1.5\n".to_vec());
    let out3 = db.query(&link, &src_key);
    assert_eq!(
        out3.ok().as_deref(),
        Some("linked:checked:let tip_limit = 450 let margin = 1.5")
    );
    assert_eq!(parse_runs.load(Ordering::Relaxed), 3);
    assert_eq!(check_runs.load(Ordering::Relaxed), 2);
    assert_eq!(link_runs.load(Ordering::Relaxed), 2);
    assert_eq!(db.stats().early_cutoffs, 0);
}

#[test]
fn dep_set_digest_is_canonical_and_tracks_absence() {
    let k1 = key_for_name("a.arcl");
    let k2 = key_for_name("b.arcl");
    let d1 = StoreKey::hash_bytes(b"v1");

    let mut left = DepSet::new();
    left.record_present(k1, d1);
    left.record_absent(k2);

    let mut right = DepSet::new();
    right.record_absent(k2);
    right.record_present(k1, d1);

    assert_eq!(left.digest(), right.digest());

    let mut with_zero = DepSet::new();
    with_zero.record_present(k1, d1);
    with_zero.record_present(k2, StoreKey::from_bytes([0u8; 32]));
    assert_ne!(left.digest(), with_zero.digest());

    let encoded = left.encode();
    let decoded = DepSet::decode(&encoded);
    assert_eq!(decoded.ok(), Some(left));
}

#[derive(Clone, Debug)]
struct DiamondBranchStage {
    name_tag: &'static str,
    shared: ParseStage,
    runs: Arc<AtomicU64>,
}

impl Stage for DiamondBranchStage {
    const NAME: &'static str = "diamond_branch";
    const VERSION: u64 = 1;
    type Input = StoreKey;
    type Output = String;

    fn key(&self, input: &Self::Input) -> StoreKey {
        let mut b = CacheKeyBuilder::new("arc.test.diamond.branch.0.1.0");
        b.put_str(self.name_tag).put_digest(input);
        b.finish()
    }

    fn encode_output(output: &Self::Output) -> Vec<u8> {
        output.as_bytes().to_vec()
    }

    fn decode_output(bytes: &[u8]) -> Result<Self::Output, QueryError> {
        String::from_utf8(bytes.to_vec())
            .map_err(|err| QueryError::Codec(format!("utf8 branch: {err}")))
    }

    fn run<R: Reads>(&self, reads: &mut R, input: &Self::Input) -> Result<Self::Output, QueryError> {
        self.runs.fetch_add(1, Ordering::Relaxed);
        let shared = reads.read_stage(&self.shared, input)?;
        Ok(format!("{}:{shared}", self.name_tag))
    }
}

#[derive(Clone, Debug)]
struct DiamondRootStage {
    left: DiamondBranchStage,
    right: DiamondBranchStage,
    runs: Arc<AtomicU64>,
}

impl Stage for DiamondRootStage {
    const NAME: &'static str = "diamond_root";
    const VERSION: u64 = 1;
    type Input = StoreKey;
    type Output = String;

    fn key(&self, input: &Self::Input) -> StoreKey {
        let mut b = CacheKeyBuilder::new("arc.test.diamond.root.0.1.0");
        b.put_digest(input);
        b.finish()
    }

    fn encode_output(output: &Self::Output) -> Vec<u8> {
        output.as_bytes().to_vec()
    }

    fn decode_output(bytes: &[u8]) -> Result<Self::Output, QueryError> {
        String::from_utf8(bytes.to_vec())
            .map_err(|err| QueryError::Codec(format!("utf8 root: {err}")))
    }

    fn run<R: Reads>(&self, reads: &mut R, input: &Self::Input) -> Result<Self::Output, QueryError> {
        self.runs.fetch_add(1, Ordering::Relaxed);
        let l = reads.read_stage(&self.left, input)?;
        let r = reads.read_stage(&self.right, input)?;
        Ok(format!("{l}|{r}"))
    }
}

#[test]
fn cold_diamond_dag_hits_cache_without_recomputing() {
    let shared_runs = Arc::new(AtomicU64::new(0));
    let left_runs = Arc::new(AtomicU64::new(0));
    let right_runs = Arc::new(AtomicU64::new(0));
    let root_runs = Arc::new(AtomicU64::new(0));

    let src_key = key_for_name("diamond.arcl");
    let ov_key = key_for_name("diamond.override.arcl");
    let shared = ParseStage {
        runs: Arc::clone(&shared_runs),
        override_key: ov_key,
    };
    let left = DiamondBranchStage {
        name_tag: "L",
        shared: shared.clone(),
        runs: Arc::clone(&left_runs),
    };
    let right = DiamondBranchStage {
        name_tag: "R",
        shared,
        runs: Arc::clone(&right_runs),
    };
    let root = DiamondRootStage {
        left,
        right,
        runs: Arc::clone(&root_runs),
    };

    let mut warm_db = QueryDb::new(MemStore::new());
    warm_db.set_input(src_key, b"let d = 40\n".to_vec());
    let first = warm_db.query(&root, &src_key);
    assert_eq!(first.ok().as_deref(), Some("L:let d = 40|R:let d = 40"));
    assert_eq!(shared_runs.load(Ordering::Relaxed), 1);
    assert_eq!(left_runs.load(Ordering::Relaxed), 1);
    assert_eq!(right_runs.load(Ordering::Relaxed), 1);
    assert_eq!(root_runs.load(Ordering::Relaxed), 1);

    let mut cold_db = QueryDb::new(warm_db.store().clone());
    cold_db.set_input(src_key, b"let d = 40\n".to_vec());
    let second = cold_db.query(&root, &src_key);
    assert_eq!(second.ok().as_deref(), Some("L:let d = 40|R:let d = 40"));
    assert_eq!(shared_runs.load(Ordering::Relaxed), 1);
    assert_eq!(left_runs.load(Ordering::Relaxed), 1);
    assert_eq!(right_runs.load(Ordering::Relaxed), 1);
    assert_eq!(root_runs.load(Ordering::Relaxed), 1);
    assert_eq!(cold_db.stats().hits, 1);
    assert_eq!(cold_db.stats().misses, 0);
}
