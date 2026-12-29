use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const SHELVES: [&str; 1] = ["std"];

fn var(name: &str) -> Result<PathBuf, io::Error> {
    env::var_os(name)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{name} is unset")))
}

fn collect(folder: &Path, name: &str, out: &mut Vec<(String, PathBuf)>) -> Result<(), io::Error> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let file = entry.file_name().to_string_lossy().into_owned();
        let name = format!("{name}/{file}");
        if entry.file_type()?.is_dir() {
            collect(&entry.path(), &name, out)?;
        } else if name.ends_with(".arcl") {
            out.push((name, entry.path()));
        }
    }
    Ok(())
}

fn main() -> Result<(), io::Error> {
    let home = var("CARGO_MANIFEST_DIR")?.join("..");
    let mut stdout = io::stdout().lock();
    let mut found = Vec::new();
    for shelf in SHELVES {
        let folder = home.join(shelf);
        writeln!(stdout, "cargo:rerun-if-changed={}", folder.display())?;
        collect(&folder, shelf, &mut found)?;
    }
    found.sort();
    let mut out = String::from("&[\n");
    for (name, path) in found {
        let path = path.display().to_string();
        writeln!(out, "    ({name:?}, include_str!({path:?})),").map_err(io::Error::other)?;
    }
    out.push_str("]\n");
    fs::write(var("OUT_DIR")?.join("shelf.rs"), out)
}
