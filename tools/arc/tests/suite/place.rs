use std::path::{Path, PathBuf};

pub(crate) fn own(module: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(module.replace("::", "-"));
    let _made = std::fs::create_dir_all(&folder);
    folder
}
