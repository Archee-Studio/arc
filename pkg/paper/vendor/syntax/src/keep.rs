use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNT: AtomicU64 = AtomicU64::new(0);

pub fn keep(out: impl AsRef<Path>, bytes: &[u8]) -> io::Result<()> {
    let out = out.as_ref();
    let part = part(out);
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&part, out));
    if written.is_err() {
        let _gone = fs::remove_file(&part);
    }
    written
}

fn part(out: &Path) -> PathBuf {
    let name = out
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    out.with_file_name(format!(".{name}.{}.{count}.part", std::process::id()))
}
