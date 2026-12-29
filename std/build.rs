use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const STD_DOMAINS: [&str; 11] = [
    "bim", "cam", "control", "core", "ecad", "env", "math", "mcad", "paper", "physics", "robotics",
];
const NORM_PACKS: [&str; 5] = ["iso", "tcvn", "asme", "iec", "ipc"];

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

fn write_table(out_path: &Path, mut found: Vec<(String, PathBuf)>) -> Result<(), io::Error> {
    found.sort_by(|(a, _), (b, _)| a.cmp(b));
    let mut out = String::from("&[
");
    for (name, path) in found {
        let path = path.display().to_string();
        writeln!(out, "    ({name:?}, include_str!({path:?})),").map_err(io::Error::other)?;
    }
    out.push_str("]
");
    fs::write(out_path, out)
}

fn main() -> Result<(), io::Error> {
    let root = var("CARGO_MANIFEST_DIR")?;
    let out_dir = var("OUT_DIR")?;
    let mut stdout = io::stdout().lock();

    let mut std_found = Vec::new();
    let pkg_arcl = root.join("package.arcl");
    if pkg_arcl.is_file() {
        writeln!(stdout, "cargo:rerun-if-changed={}", pkg_arcl.display())?;
        std_found.push(("std/package.arcl".to_owned(), pkg_arcl));
    }
    for domain in STD_DOMAINS {
        let folder = root.join(domain);
        if folder.is_dir() {
            collect(&folder, &format!("std/{domain}"), &mut stdout, &mut std_found)?;
        }
        let file = root.join(format!("{domain}.arcl"));
        if file.is_file() {
            writeln!(stdout, "cargo:rerun-if-changed={}", file.display())?;
            std_found.push((format!("std/{domain}.arcl"), file));
        }
    }
    write_table(&out_dir.join("shelf.rs"), std_found)?;

    let mut norm_found = Vec::new();
    for pack in NORM_PACKS {
        let folder = root.join("norms").join(pack);
        collect(&folder, &format!("std/norms/{pack}"), &mut stdout, &mut norm_found)?;
    }
    write_table(&out_dir.join("norms_shelf.rs"), norm_found)
}
