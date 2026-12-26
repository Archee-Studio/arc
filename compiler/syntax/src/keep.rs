use std::io;
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

#[cfg(not(target_arch = "wasm32"))]
static COUNT: AtomicU64 = AtomicU64::new(0);

#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(target_arch = "wasm32")]
pub fn keep(_out: impl AsRef<Path>, _bytes: &[u8]) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "atomic file writes are unavailable on wasm32",
    ))
}

#[cfg(not(target_arch = "wasm32"))]
fn part(out: &Path) -> PathBuf {
    let name = out
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    out.with_file_name(format!(".{name}.{}.{count}.part", std::process::id()))
}

#[cfg(test)]
#[path = "keep.test.rs"]
mod tests;
