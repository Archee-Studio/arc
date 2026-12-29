use std::collections::{BTreeSet, VecDeque};

pub use crate::mcp::workload::format_workload_summary;
use arc_compiler::syntax::{File, ItemKind, parse};
use arc_sys::fs::Fs;
use arc_kernel::units::WorkloadProfile;

use crate::error::DriveError;
use crate::files::{join_path, norm_rel_path, read_utf8};

const MAX_DEPTH: usize = 3;
const MAX_FILES: usize = 32;

fn is_ident(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn dir_of(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some(("", _)) => "/",
        Some((d, _)) => d,
        None => ".",
    }
}

fn local_use_rel(segments: &[String]) -> Option<String> {
    if segments.is_empty() || segments.first().map(String::as_str) == Some("std") {
        return None;
    }
    if segments
        .iter()
        .any(|s| s.is_empty() || !s.chars().all(is_ident))
    {
        return None;
    }
    Some(format!("{}.arcl", segments.join("/")))
}

fn is_file(fs: &dyn Fs, path: &str) -> bool {
    matches!(fs.exists(path), Ok(true)) && matches!(fs.is_dir(path), Ok(false))
}

#[must_use]
pub fn classify_sources_workload(sources: &[&str]) -> WorkloadProfile {
    let parsed: Vec<File> = sources.iter().map(|src| parse(src).file).collect();
    let refs: Vec<&File> = parsed.iter().collect();
    crate::mcp::workload::classify_files(&refs).0
}

#[must_use]
pub fn classify_source_workload(source: &str) -> WorkloadProfile {
    classify_sources_workload(&[source])
}

pub fn classify_file_workload(fs: &dyn Fs, file: &str) -> Result<WorkloadProfile, DriveError> {
    let root = norm_rel_path(file).to_owned();
    let rdir = dir_of(&root).to_owned();
    let mut files: Vec<File> = Vec::new();
    let mut seen = BTreeSet::from([root.clone()]);
    let mut queue = VecDeque::from([(root, 0_usize)]);
    while let Some((path, depth)) = queue.pop_front() {
        let src = if depth == 0 {
            read_utf8(fs, file)?
        } else if let Ok(text) = read_utf8(fs, &path) {
            text
        } else {
            continue;
        };
        let parsed = parse(&src).file;
        let cdir = dir_of(&path);
        if depth < MAX_DEPTH && seen.len() < MAX_FILES {
            for item in &parsed.items {
                let ItemKind::Use(decl) = &item.kind else {
                    continue;
                };
                let Some(rel) = local_use_rel(&decl.path.segments) else {
                    continue;
                };
                let root_rel = join_path(&rdir, &rel);
                let hit = if is_file(fs, &root_rel) {
                    Some(root_rel)
                } else if cdir != rdir {
                    let local = join_path(cdir, &rel);
                    is_file(fs, &local).then_some(local)
                } else {
                    None
                };
                if let Some(target) = hit {
                    let norm = norm_rel_path(&target).to_owned();
                    if seen.insert(norm.clone()) {
                        queue.push_back((norm, depth.saturating_add(1)));
                    }
                }
            }
        }
        files.push(parsed);
    }
    let refs: Vec<&File> = files.iter().collect();
    Ok(crate::mcp::workload::classify_files(&refs).0)
}

#[cfg(test)]
mod tests {
    use super::{classify_file_workload, classify_source_workload, format_workload_summary};
    use arc_sys::fs::MemFs;
    use arc_kernel::units::WorkloadDim;

    fn check(cond: bool, msg: &'static str) -> Result<(), String> {
        if cond { Ok(()) } else { Err(msg.to_owned()) }
    }

    #[test]
    fn delegates_single_and_multifile_to_mcp_ast_classifier() -> Result<(), String> {
        let pure = classify_source_workload(
            "arcl 0.1.0\nuse std.paper.sheet.{Cad}\npub part Drawing() {}\n",
        );
        check(pure.max_dim == WorkloadDim::Dim2, "expected Dim2")?;
        check(pure.is_pure_2d_or_below(), "expected pure 2D")?;
        check(
            format_workload_summary(&pure) == "Dim2 (2D Paper/Planar) [pure, 0 bridges]",
            "summary mismatch",
        )?;

        let fs = MemFs::from_entries(vec![
            (
                "kit/entry.arcl".to_owned(),
                b"arcl 0.1.0\nuse sub.gear.{Gear}\npub part Top() {}\n".to_vec(),
            ),
            (
                "kit/sub/gear.arcl".to_owned(),
                b"arcl 0.1.0\nuse entry.{Top}\nuse std.mcad.shape.{Cylinder}\nuse std.paper.sheet.{Cad}\npub part Gear() {}\n".to_vec(),
            ),
        ])
        .map_err(|e| e.to_string())?;
        let multi = classify_file_workload(&fs, "kit/entry.arcl").map_err(|e| e.to_string())?;
        check(multi.max_dim == WorkloadDim::Dim3, "expected Dim3")?;
        check(
            multi.requires_3d() && !multi.is_pure_2d_or_below(),
            "expected requires_3d",
        )?;
        Ok(())
    }
}
