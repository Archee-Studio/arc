use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn var(name: &str) -> Result<PathBuf, io::Error> {
    env::var_os(name)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{name} is unset")))
}

fn files(root: &Path, folder: &Path, found: &mut Vec<(String, PathBuf)>) -> Result<(), io::Error> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            files(root, &path, found)?;
        } else {
            let name = path.strip_prefix(root).map_err(io::Error::other)?;
            found.push((name.to_string_lossy().replace('\\', "/"), path));
        }
    }
    Ok(())
}

fn main() -> Result<(), io::Error> {
    if env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|name| name == "msvc") {
        writeln!(
            io::stdout().lock(),
            "cargo:rustc-link-arg-bins=/STACK:8388608"
        )?;
    }
    let home = var("CARGO_MANIFEST_DIR")?.join("../../std/templates");
    writeln!(
        io::stdout().lock(),
        "cargo:rerun-if-changed={}",
        home.display()
    )?;
    let mut out = "pub(crate) const ARCHETYPES: &[Archetype] = &[\n".to_owned();
    for row in fs::read_to_string(home.join("list.tsv"))?.lines() {
        let (name, summary) = row
            .split_once('\t')
            .ok_or_else(|| io::Error::other(format!("list.tsv: no tab in `{row}`")))?;
        let root = home.join(name);
        let mut found = Vec::new();
        files(&root, &root, &mut found)?;
        found.sort_by_key(|(file, _)| (file.contains('/'), file.clone()));
        writeln!(
            out,
            "    Archetype {{ name: {name:?}, summary: {summary:?}, files: &["
        )
        .map_err(io::Error::other)?;
        for (file, path) in found {
            writeln!(
                out,
                "        ({file:?}, include_str!({:?})),",
                path.display().to_string()
            )
            .map_err(io::Error::other)?;
        }
        out.push_str("    ] },\n");
    }
    out.push_str("];\n");
    fs::write(var("OUT_DIR")?.join("templates.rs"), out)
}
