use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const FOLDERS: [(&str, &str); 1] = [("std", "")];

fn var(name: &str) -> Result<PathBuf, io::Error> {
    env::var_os(name)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{name} is unset")))
}

fn names(folder: &Path, suffix: &str) -> Result<Vec<String>, io::Error> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type()?.is_file() && name.ends_with(suffix) {
            found.push(name);
        }
    }
    found.sort();
    Ok(found)
}

fn main() -> Result<(), io::Error> {
    let share = var("CARGO_MANIFEST_DIR")?.join("..");
    let mut stdout = io::stdout().lock();
    let mut out = String::from("pub(crate) const FILES: &[(&str, &str)] = &[\n");
    for (folder, suffix) in FOLDERS {
        let dir = share.join(folder);
        writeln!(stdout, "cargo:rerun-if-changed={}", dir.display())?;
        for name in names(&dir, suffix)? {
            let path = dir.join(&name).display().to_string();
            writeln!(
                out,
                "    ({:?}, include_str!({path:?})),",
                format!("{folder}/{name}")
            )
            .map_err(io::Error::other)?;
        }
    }
    out.push_str("];\n");
    fs::write(var("OUT_DIR")?.join("share.rs"), out)
}
