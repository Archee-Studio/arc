use crate::front::cache::store::{CacheKeyBuilder, StoreKey};
use blake3::Hasher;

use crate::front::cache::host::error::SessionError;

pub const HOST_CONFIG_DOMAIN: &str = "arc.drive.host.0.1.0";
pub const WORKSPACE_KEY_DOMAIN: &str = "arc.drive.workspace.0.1.0";
pub const HOST_CONFIG_INPUT_DOMAIN: &str = "arc.drive.host.input.0.1.0";
pub const DEFAULT_CACHE_REL_PREFIX: &str = ".cache/arc/0.1.0/ws";
pub const DEFAULT_CACHE_BUDGET_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const DEFAULT_TARGET_TRIPLE: &str = "native";
pub const DEFAULT_WORKERS: usize = 1;

const TAG_STR: u8 = 1;
const TAG_U64: u8 = 3;

fn push_tag_str(hasher: &mut Hasher, text: &str) {
    let bytes = text.as_bytes();
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let _h1 = hasher.update(&[TAG_STR]);
    let _h2 = hasher.update(&len.to_le_bytes());
    let _h3 = hasher.update(bytes);
}

fn push_tag_u64(hasher: &mut Hasher, value: u64) {
    let _h1 = hasher.update(&[TAG_U64]);
    let _h2 = hasher.update(&value.to_le_bytes());
}

fn trim_trailing_slashes(text: &str) -> &str {
    let mut end = text.len();
    let bytes = text.as_bytes();
    while end > 1 {
        if bytes.get(end.saturating_sub(1)) == Some(&b'/') {
            end = end.saturating_sub(1);
        } else {
            break;
        }
    }
    text.get(..end).unwrap_or(text)
}

pub fn normalize_workspace_root(root: &str) -> String {
    let slash = root.replace('\\', "/");
    trim_trailing_slashes(&slash).to_owned()
}

pub fn workspace_key(root: &str) -> [u8; 32] {
    let norm = normalize_workspace_root(root);
    let mut hasher = Hasher::new();
    push_tag_str(&mut hasher, WORKSPACE_KEY_DOMAIN);
    push_tag_str(&mut hasher, &norm);
    *hasher.finalize().as_bytes()
}

pub fn workspace_key_hex(root: &str) -> String {
    StoreKey::from_bytes(workspace_key(root)).to_hex()
}

pub fn default_cache_root(home_dir: &str, workspace_root: &str) -> String {
    let slash_home = home_dir.replace('\\', "/");
    let clean_home = trim_trailing_slashes(&slash_home);
    let ws_hex = workspace_key_hex(workspace_root);
    if clean_home.is_empty() {
        return format!("{DEFAULT_CACHE_REL_PREFIX}/{ws_hex}");
    }
    if clean_home == "/" {
        return format!("/{DEFAULT_CACHE_REL_PREFIX}/{ws_hex}");
    }
    format!("{clean_home}/{DEFAULT_CACHE_REL_PREFIX}/{ws_hex}")
}

pub fn host_config_input_key() -> StoreKey {
    let mut builder = CacheKeyBuilder::new(HOST_CONFIG_INPUT_DOMAIN);
    builder.put_str(HOST_CONFIG_DOMAIN);
    builder.finish()
}

fn check_non_empty_field(field: &'static str, value: &str) -> Result<(), SessionError> {
    if value.is_empty() {
        return Err(SessionError::EmptyField { field });
    }
    if value.as_bytes().contains(&0) {
        return Err(SessionError::ContainsNull { field });
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostConfig {
    pub workspace_root: String,
    pub cache_root: String,
    pub cache_budget_bytes: u64,
    pub target_triple: String,
    pub workers: usize,
    pub allow_gpu: bool,
}

impl HostConfig {
    pub fn for_workspace(workspace_root: impl Into<String>) -> Result<Self, SessionError> {
        let root = workspace_root.into();
        let cache_root = default_cache_root("~", &root);
        let cfg = Self {
            workspace_root: root,
            cache_root,
            cache_budget_bytes: DEFAULT_CACHE_BUDGET_BYTES,
            target_triple: DEFAULT_TARGET_TRIPLE.to_owned(),
            workers: DEFAULT_WORKERS,
            allow_gpu: false,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn for_workspace_with_home(
        workspace_root: impl Into<String>,
        home_dir: &str,
    ) -> Result<Self, SessionError> {
        let root = workspace_root.into();
        let cache_root = default_cache_root(home_dir, &root);
        let cfg = Self {
            workspace_root: root,
            cache_root,
            cache_budget_bytes: DEFAULT_CACHE_BUDGET_BYTES,
            target_triple: DEFAULT_TARGET_TRIPLE.to_owned(),
            workers: DEFAULT_WORKERS,
            allow_gpu: false,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn with_cache_root(mut self, cache_root: impl Into<String>) -> Self {
        self.cache_root = cache_root.into();
        self
    }

    pub const fn with_cache_budget_bytes(mut self, cache_budget_bytes: u64) -> Self {
        self.cache_budget_bytes = cache_budget_bytes;
        self
    }

    pub fn with_target_triple(mut self, target_triple: impl Into<String>) -> Self {
        self.target_triple = target_triple.into();
        self
    }

    pub const fn with_workers(mut self, workers: usize) -> Self {
        self.workers = workers;
        self
    }

    pub const fn with_allow_gpu(mut self, allow_gpu: bool) -> Self {
        self.allow_gpu = allow_gpu;
        self
    }

    pub fn resolved_cache_root(&self, home_dir: &str) -> String {
        if let Some(rest) = self.cache_root.strip_prefix("~/") {
            let slash_home = home_dir.replace('\\', "/");
            let clean_home = trim_trailing_slashes(&slash_home);
            if clean_home.is_empty() {
                return rest.to_owned();
            }
            if clean_home == "/" {
                return format!("/{rest}");
            }
            return format!("{clean_home}/{rest}");
        }
        self.cache_root.clone()
    }

    pub fn validate(&self) -> Result<(), SessionError> {
        check_non_empty_field("workspace_root", &self.workspace_root)?;
        check_non_empty_field("cache_root", &self.cache_root)?;
        check_non_empty_field("target_triple", &self.target_triple)?;
        if self.cache_budget_bytes == 0 {
            return Err(SessionError::ZeroBudget);
        }
        if self.workers == 0 {
            return Err(SessionError::ZeroWorkers);
        }
        Ok(())
    }

    pub fn config_digest(&self) -> [u8; 32] {
        let mut hasher = Hasher::new();
        push_tag_str(&mut hasher, HOST_CONFIG_DOMAIN);
        push_tag_str(&mut hasher, &self.workspace_root);
        push_tag_str(&mut hasher, &self.cache_root);
        push_tag_u64(&mut hasher, self.cache_budget_bytes);
        push_tag_str(&mut hasher, &self.target_triple);
        push_tag_u64(&mut hasher, u64::try_from(self.workers).unwrap_or(u64::MAX));
        push_tag_u64(&mut hasher, u64::from(self.allow_gpu));
        *hasher.finalize().as_bytes()
    }

    pub fn config_key(&self) -> StoreKey {
        StoreKey::from_bytes(self.config_digest())
    }
}
