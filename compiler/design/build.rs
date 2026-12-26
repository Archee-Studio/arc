use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const FOLDERS: [(&str, &str); 6] = [
    ("std", ""),
    ("std/parts", ""),
    ("std/robots", ""),
    ("std/rules", ""),
    ("std/standards", "tables/"),
    ("docs/guide", ""),
];

fn var(name: &str) -> Result<PathBuf, io::Error> {
    env::var_os(name)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{name} is unset")))
}

fn names(folder: &Path) -> Result<Vec<String>, io::Error> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type()?.is_file() && !name.starts_with('.') {
            found.push(name);
        }
    }
    found.sort();
    Ok(found)
}

fn main() -> Result<(), io::Error> {
    let share = var("CARGO_MANIFEST_DIR")?.join("../..");
    let embed = env::var("ARC_EMBED").map_or(true, |value| value != "0");
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "cargo:rerun-if-env-changed=ARC_EMBED")?;
    let mut out = format!("pub(crate) const EMBEDDED: bool = {embed};\n");
    out.push_str("pub(crate) const FILES: &[(&str, &str)] = &[\n");
    for (folder, lead) in FOLDERS.iter().filter(|_| embed) {
        let dir = share.join(folder);
        writeln!(stdout, "cargo:rerun-if-changed={}", dir.display())?;
        let root = folder.split('/').next().unwrap_or(folder);
        for name in names(&dir)? {
            let path = dir.join(&name).display().to_string();
            writeln!(
                out,
                "    ({:?}, include_str!({path:?})),",
                format!("{root}/{lead}{name}")
            )
            .map_err(io::Error::other)?;
        }
    }
    out.push_str("];\n");
    fs::write(var("OUT_DIR")?.join("share.rs"), out)
}
