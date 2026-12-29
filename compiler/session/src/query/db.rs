use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::store::{CacheKeyBuilder, ObjectStore, StoreKey};

use crate::query::deps::{DepSet, read_key, read_u64};
use crate::query::error::QueryError;
use crate::query::traits::{Reads, Stage};

const NODE_DOMAIN: &str = "arc.query.node.0.1.0";
const MANIFEST_DOMAIN: &str = "arc.query.manifest.0.1.0";
const PAYLOAD_DOMAIN: &str = "arc.query.payload.0.1.0";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueryStats {
    pub hits: u64,
    pub misses: u64,
    pub early_cutoffs: u64,
}

#[derive(Clone, Debug)]
struct MemoRecord {
    stage_version: u64,
    output_digest: StoreKey,
    output_bytes: Vec<u8>,
    input_deps: DepSet,
    child_deps: BTreeMap<StoreKey, StoreKey>,
    verified_rev: u64,
}

type DecodedManifest = (u64, StoreKey, StoreKey, DepSet, BTreeMap<StoreKey, StoreKey>);

impl MemoRecord {
    fn encode_manifest(&self, payload_key: &StoreKey) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.stage_version.to_le_bytes());
        out.extend_from_slice(self.output_digest.as_bytes());
        out.extend_from_slice(payload_key.as_bytes());
        let deps_bytes = self.input_deps.encode();
        let deps_len = u64::try_from(deps_bytes.len()).unwrap_or(u64::MAX);
        out.extend_from_slice(&deps_len.to_le_bytes());
        out.extend_from_slice(&deps_bytes);
        let child_count = u64::try_from(self.child_deps.len()).unwrap_or(u64::MAX);
        out.extend_from_slice(&child_count.to_le_bytes());
        for (child_key, child_digest) in &self.child_deps {
            out.extend_from_slice(child_key.as_bytes());
            out.extend_from_slice(child_digest.as_bytes());
        }
        out
    }

    fn decode_manifest(bytes: &[u8]) -> Result<DecodedManifest, QueryError> {
        let mut cursor = bytes;
        let version = read_u64(&mut cursor)?;
        let output_digest = read_key(&mut cursor)?;
        let payload_key = read_key(&mut cursor)?;
        let deps_len_u64 = read_u64(&mut cursor)?;
        let deps_len = usize::try_from(deps_len_u64)
            .map_err(|err| QueryError::Codec(format!("dep length overflow: {err}")))?;
        let Some((deps_slice, rest)) = cursor.split_at_checked(deps_len) else {
            return Err(QueryError::Codec("truncated manifest deps".to_owned()));
        };
        cursor = rest;
        let input_deps = DepSet::decode(deps_slice)?;
        let child_count = read_u64(&mut cursor)?;
        let mut child_deps = BTreeMap::new();
        for _ in 0..child_count {
            let ck = read_key(&mut cursor)?;
            let cd = read_key(&mut cursor)?;
            child_deps.insert(ck, cd);
        }
        if !cursor.is_empty() {
            return Err(QueryError::Codec("trailing bytes in manifest".to_owned()));
        }
        Ok((version, output_digest, payload_key, input_deps, child_deps))
    }
}

type VerifierClosure<S> = dyn Fn(&mut QueryDb<S>) -> Result<StoreKey, QueryError>;

struct Verifier<S: ObjectStore>(Box<VerifierClosure<S>>);

impl<S: ObjectStore> fmt::Debug for Verifier<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Verifier")
    }
}

#[derive(Debug)]
pub struct QueryDb<S: ObjectStore> {
    store: S,
    inputs: BTreeMap<StoreKey, Vec<u8>>,
    input_digests: BTreeMap<StoreKey, StoreKey>,
    memo: BTreeMap<StoreKey, MemoRecord>,
    verifiers: BTreeMap<StoreKey, Verifier<S>>,
    revision: u64,
    stats: QueryStats,
    active_stack: Vec<StoreKey>,
}

impl<S: ObjectStore + 'static> QueryDb<S> {
    pub fn new(store: S) -> Self {
        Self {
            store,
            inputs: BTreeMap::new(),
            input_digests: BTreeMap::new(),
            memo: BTreeMap::new(),
            verifiers: BTreeMap::new(),
            revision: 1,
            stats: QueryStats::default(),
            active_stack: Vec::new(),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn stats(&self) -> QueryStats {
        self.stats
    }

    pub fn reset_stats(&mut self) {
        self.stats = QueryStats::default();
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    pub fn set_input(&mut self, key: StoreKey, data: Vec<u8>) {
        let digest = StoreKey::hash_bytes(&data);
        if self.input_digests.get(&key) == Some(&digest) {
            return;
        }
        self.inputs.insert(key, data);
        self.input_digests.insert(key, digest);
        self.revision = self.revision.saturating_add(1);
    }

    pub fn remove_input(&mut self, key: &StoreKey) -> bool {
        let removed = self.inputs.remove(key).is_some();
        let _ = self.input_digests.remove(key);
        if removed {
            self.revision = self.revision.saturating_add(1);
        }
        removed
    }

    pub fn deps_of(&self, node_key: &StoreKey) -> Option<&DepSet> {
        self.memo.get(node_key).map(|m| &m.input_deps)
    }

    pub fn node_key<St: Stage>(stage: &St, input: &St::Input) -> StoreKey {
        let mut builder = CacheKeyBuilder::new(NODE_DOMAIN);
        builder
            .put_str(St::NAME)
            .put_u64(St::VERSION)
            .put_digest(&stage.key(input));
        builder.finish()
    }

    pub fn query<St>(&mut self, stage: &St, input: &St::Input) -> Result<St::Output, QueryError>
    where
        St: Stage + Clone + 'static,
        St::Input: 'static,
        St::Output: 'static,
    {
        let (output, _, _) = self.execute_stage(stage, input)?;
        Ok(output)
    }

    fn manifest_key(node_key: &StoreKey) -> StoreKey {
        let mut b = CacheKeyBuilder::new(MANIFEST_DOMAIN);
        b.put_digest(node_key);
        b.finish()
    }

    fn payload_key(node_key: &StoreKey, output_digest: &StoreKey) -> StoreKey {
        let mut b = CacheKeyBuilder::new(PAYLOAD_DOMAIN);
        b.put_digest(node_key).put_digest(output_digest);
        b.finish()
    }

    fn inputs_match(&self, deps: &DepSet) -> bool {
        for (key, expected) in deps.iter() {
            if self.input_digests.get(key) != expected {
                return false;
            }
        }
        true
    }

    fn verify_manifest_cold(
        &mut self,
        node_key: &StoreKey,
        visiting: &mut BTreeSet<StoreKey>,
    ) -> Result<Option<StoreKey>, QueryError> {
        if let Some(record) = self.memo.get(node_key)
            && record.verified_rev == self.revision
        {
            return Ok(Some(record.output_digest));
        }
        if !visiting.insert(*node_key) {
            return Ok(None);
        }
        let res = (|| -> Result<Option<StoreKey>, QueryError> {
            let mkey = Self::manifest_key(node_key);
            let Some(raw) = self.store.get(&mkey)? else {
                return Ok(None);
            };
            let (version, output_digest, payload_key, input_deps, child_deps) =
                MemoRecord::decode_manifest(&raw)?;
            if !self.inputs_match(&input_deps) {
                return Ok(None);
            }
            for (child_key, expected_digest) in &child_deps {
                let child_actual = self.verify_manifest_cold(child_key, visiting)?;
                if child_actual.as_ref() != Some(expected_digest) {
                    return Ok(None);
                }
            }
            let Some(output_bytes) = self.store.get(&payload_key)? else {
                return Ok(None);
            };
            if StoreKey::hash_bytes(&output_bytes) != output_digest {
                return Ok(None);
            }
            self.memo.insert(
                *node_key,
                MemoRecord {
                    stage_version: version,
                    output_digest,
                    output_bytes,
                    input_deps,
                    child_deps,
                    verified_rev: self.revision,
                },
            );
            Ok(Some(output_digest))
        })();
        visiting.remove(node_key);
        res
    }

    fn register_verifier<St>(&mut self, node_key: StoreKey, stage: &St, input: &St::Input)
    where
        St: Stage + Clone + 'static,
        St::Input: 'static,
        St::Output: 'static,
    {
        if let std::collections::btree_map::Entry::Vacant(entry) = self.verifiers.entry(node_key) {
            let st = stage.clone();
            let inp = input.clone();
            let closure = Box::new(move |db: &mut QueryDb<S>| {
                let (_, digest, _) = db.execute_stage(&st, &inp)?;
                Ok(digest)
            });
            entry.insert(Verifier(closure));
        }
    }

    fn is_memo_green(&mut self, node_key: &StoreKey) -> Result<bool, QueryError> {
        let Some(record) = self.memo.get(node_key) else {
            return Ok(false);
        };
        if record.verified_rev == self.revision {
            return Ok(true);
        }
        if !self.inputs_match(&record.input_deps) {
            return Ok(false);
        }
        let child_deps = record.child_deps.clone();
        for (child_key, expected_digest) in child_deps {
            let verifier_opt = self.verifiers.remove(&child_key);
            let actual_digest = if let Some(verifier) = verifier_opt {
                let res = (verifier.0)(self);
                self.verifiers.insert(child_key, verifier);
                res?
            } else if self.memo.contains_key(&child_key) {
                if !self.is_memo_green(&child_key)? {
                    return Ok(false);
                }
                match self.memo.get(&child_key) {
                    Some(rec) => rec.output_digest,
                    None => return Ok(false),
                }
            } else {
                let mut visited = BTreeSet::new();
                match self.verify_manifest_cold(&child_key, &mut visited)? {
                    Some(d) => d,
                    None => return Ok(false),
                }
            };
            if actual_digest != expected_digest {
                return Ok(false);
            }
        }
        if let Some(record) = self.memo.get_mut(node_key) {
            record.verified_rev = self.revision;
        }
        Ok(true)
    }

    fn execute_stage<St>(
        &mut self,
        stage: &St,
        input: &St::Input,
    ) -> Result<(St::Output, StoreKey, StoreKey), QueryError>
    where
        St: Stage + Clone + 'static,
        St::Input: 'static,
        St::Output: 'static,
    {
        let node_key = Self::node_key(stage, input);
        if self.active_stack.contains(&node_key) {
            return Err(QueryError::Cycle {
                stage: St::NAME.to_owned(),
                key: node_key.to_hex(),
            });
        }
        self.register_verifier(node_key, stage, input);

        if self.memo.contains_key(&node_key) {
            let green = self.is_memo_green(&node_key)?;
            if green
                && let Some(record) = self.memo.get(&node_key)
                && record.stage_version == St::VERSION
            {
                let out = St::decode_output(&record.output_bytes)?;
                let digest = record.output_digest;
                self.stats.hits = self.stats.hits.saturating_add(1);
                return Ok((out, digest, node_key));
            }
        } else {
            let mut visited = BTreeSet::new();
            if let Some(digest) = self.verify_manifest_cold(&node_key, &mut visited)?
                && let Some(record) = self.memo.get(&node_key)
                && record.stage_version == St::VERSION
            {
                let out = St::decode_output(&record.output_bytes)?;
                self.stats.hits = self.stats.hits.saturating_add(1);
                return Ok((out, digest, node_key));
            }
        }

        let prev_digest = self.memo.get(&node_key).map(|r| r.output_digest);
        self.active_stack.push(node_key);
        let mut reader = QueryReader {
            db: self,
            input_deps: DepSet::new(),
            child_deps: BTreeMap::new(),
        };
        let run_res = stage.run(&mut reader, input);
        let input_deps = reader.input_deps;
        let child_deps = reader.child_deps;
        let _ = self.active_stack.pop();

        let output = run_res?;
        let output_bytes = St::encode_output(&output);
        let output_digest = StoreKey::hash_bytes(&output_bytes);
        self.stats.misses = self.stats.misses.saturating_add(1);
        if prev_digest == Some(output_digest) {
            self.stats.early_cutoffs = self.stats.early_cutoffs.saturating_add(1);
        }

        let record = MemoRecord {
            stage_version: St::VERSION,
            output_digest,
            output_bytes,
            input_deps,
            child_deps,
            verified_rev: self.revision,
        };
        let payload_key = Self::payload_key(&node_key, &output_digest);
        self.store.put(&payload_key, &record.output_bytes)?;
        let manifest_bytes = record.encode_manifest(&payload_key);
        self.store
            .put(&Self::manifest_key(&node_key), &manifest_bytes)?;
        self.memo.insert(node_key, record);
        Ok((output, output_digest, node_key))
    }
}

#[derive(Debug)]
pub struct QueryReader<'a, S: ObjectStore> {
    db: &'a mut QueryDb<S>,
    input_deps: DepSet,
    child_deps: BTreeMap<StoreKey, StoreKey>,
}

impl<S: ObjectStore + 'static> Reads for QueryReader<'_, S> {
    fn read_input(&mut self, key: &StoreKey) -> Result<Option<Vec<u8>>, QueryError> {
        match (self.db.inputs.get(key), self.db.input_digests.get(key)) {
            (Some(bytes), Some(digest)) => {
                self.input_deps.record_present(*key, *digest);
                Ok(Some(bytes.clone()))
            }
            _ => {
                self.input_deps.record_absent(*key);
                Ok(None)
            }
        }
    }

    fn input_digest(&mut self, key: &StoreKey) -> Result<Option<StoreKey>, QueryError> {
        match self.db.input_digests.get(key) {
            Some(digest) => {
                self.input_deps.record_present(*key, *digest);
                Ok(Some(*digest))
            }
            None => {
                self.input_deps.record_absent(*key);
                Ok(None)
            }
        }
    }

    fn exists(&mut self, key: &StoreKey) -> Result<bool, QueryError> {
        match self.db.input_digests.get(key) {
            Some(digest) => {
                self.input_deps.record_present(*key, *digest);
                Ok(true)
            }
            None => {
                self.input_deps.record_absent(*key);
                Ok(false)
            }
        }
    }

    fn read_stage<St>(&mut self, stage: &St, input: &St::Input) -> Result<St::Output, QueryError>
    where
        St: Stage + Clone + 'static,
        St::Input: 'static,
        St::Output: 'static,
    {
        let (output, output_digest, child_node_key) = self.db.execute_stage(stage, input)?;
        self.child_deps.insert(child_node_key, output_digest);
        Ok(output)
    }
}
