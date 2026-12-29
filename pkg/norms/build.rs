use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const PACKS: [&str; 5] = ["iso", "tcvn", "asme", "iec", "ipc"];

fn var(name: &str) -> Result<PathBuf, io::Error> {
    env::var_os(name)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{name} is unset")))
}

fn collect(
    folder: &Path,
    name: &str,
    stdout: &mut io::StdoutLock<'_>,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), io::Error> {
    writeln!(stdout, "cargo:rerun-if-changed={}", folder.display())?;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let file = entry.file_name().to_string_lossy().into_owned();
        let entry_name = format!("{name}/{file}");
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect(&path, &entry_name, stdout, out)?;
        } else if entry_name.ends_with(".arcl") {
            writeln!(stdout, "cargo:rerun-if-changed={}", path.display())?;
            out.push((entry_name, path));
        }
    }
    Ok(())
}

fn main() -> Result<(), io::Error> {
    let root = var("CARGO_MANIFEST_DIR")?;
    let mut stdout = io::stdout().lock();
    let mut found = Vec::new();
    for pack in PACKS {
        let folder = root.join(pack);
        let prefix = format!("pkg/norms/{pack}");
        collect(&folder, &prefix, &mut stdout, &mut found)?;
    }
    found.sort_by(|(a, _), (b, _)| a.cmp(b));
    let mut out = String::from("&[\n");
    for (name, path) in found {
        let path = path.display().to_string();
        writeln!(out, "    ({name:?}, include_str!({path:?})),").map_err(io::Error::other)?;
    }
    out.push_str("]\n");
    fs::write(var("OUT_DIR")?.join("shelf.rs"), out)
}
