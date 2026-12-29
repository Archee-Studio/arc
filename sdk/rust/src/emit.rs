use std::collections::BTreeSet;

use arc_compiler::air::{Digest, EffectProvide, SemVer};
use arc_compiler::check::compile_unit;
use arc_compiler::link::{WorkspacePolicy, link_units};
use arc_machine::machine;
use arc_sys::format::Wish;
use arc_sys::fs::Fs;

use crate::error::ApiError;
use crate::formats::{asked, formats, stage, write_all};
use crate::types::{EmitOutput, EmittedArtifact, LinkOutput};

fn unit_file_name(name: &str) -> String {
    if name.ends_with(".arcl") {
        name.to_owned()
    } else {
        format!("{name}.arcl")
    }
}

fn join_out_path(out_dir: &str, rel_path: &str) -> String {
    let prefix = out_dir.trim_end_matches('/');
    if prefix.is_empty() || prefix == "." {
        rel_path.to_owned()
    } else {
        format!("{prefix}/{rel_path}")
    }
}

fn write_artifact<F: Fs>(
    fs: &mut F,
    view: &str,
    out_dir: &str,
    rel_path: &str,
    bytes: &[u8],
) -> Result<EmittedArtifact, ApiError> {
    let path = join_out_path(out_dir, rel_path);
    fs.write_atomic(&path, bytes)?;
    let blake3_hex = blake3::hash(bytes).to_hex().to_string();
    Ok(EmittedArtifact {
        view: view.to_owned(),
        path,
        bytes_len: bytes.len(),
        blake3_hex,
    })
}

fn ambient_emit_policy(needs: &[String], provides: &[(String, String)]) -> WorkspacePolicy {
    let provided: BTreeSet<&str> = provides.iter().map(|(svc, _)| svc.as_str()).collect();
    let mut seen = BTreeSet::new();
    let mut workspace_provides = Vec::new();
    for service in needs {
        if provided.contains(service.as_str()) || !seen.insert(service.as_str()) {
            continue;
        }
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"arc.api.ambient.0.1.0:");
        hasher.update(service.as_bytes());
        workspace_provides.push(EffectProvide {
            service: service.clone(),
            layer: "unbound-ambient".to_owned(),
            digest: Digest::from_hash(hasher.finalize()),
        });
    }
    WorkspacePolicy {
        workspace_provides,
        ..WorkspacePolicy::default()
    }
}

pub(crate) fn run_emit_views<F: Fs>(
    fs: &mut F,
    name: &str,
    source: &str,
    out_dir: &str,
    views: &[&str],
) -> Result<EmitOutput, ApiError> {
    if name.trim().is_empty() {
        return Err(ApiError::InvalidInput {
            context: "design name must not be empty",
        });
    }
    if name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || name.chars().any(char::is_control)
    {
        return Err(ApiError::InvalidInput {
            context: "design name must not contain path separators or control characters",
        });
    }
    let file_name = unit_file_name(name);
    let unit = compile_unit(name, SemVer::new(0, 1, 0), &[(file_name.as_str(), source)])?;
    let policy = ambient_emit_policy(&unit.checked.needs, &unit.checked.provides);
    let read = |path: &str| {
        if path == file_name {
            return Some(source.to_owned());
        }
        String::from_utf8(fs.read(path).ok()?).ok()
    };
    let rows = formats();
    let jobs = views.iter().map(|view| asked(&rows, view));
    let jobs = jobs.collect::<Result<Vec<_>, _>>().map_err(ApiError::Format)?;
    let (digest, shelf) = stage(name, &unit, &policy, machine(&file_name, &read, None))?;
    let made = write_all(&jobs, name, &Wish::default(), &shelf).map_err(ApiError::Format)?;
    let mut artifacts = Vec::new();
    for (view, made) in made {
        for file in made.files {
            artifacts.push(write_artifact(fs, view, out_dir, &file.path, &file.bytes)?);
        }
    }
    Ok(EmitOutput {
        world_digest: digest.to_string(),
        artifacts,
    })
}

pub(crate) fn run_link_units(units: &[(&str, &str)]) -> Result<LinkOutput, ApiError> {
    if units.is_empty() {
        return Err(ApiError::InvalidInput {
            context: "at least one compilation unit is required",
        });
    }
    let mut buffers = Vec::with_capacity(units.len());
    for &(name, source) in units {
        let file_name = unit_file_name(name);
        let compiled = compile_unit(name, SemVer::new(0, 1, 0), &[(file_name.as_str(), source)])?;
        buffers.push(compiled.packet.bytes);
    }
    let slices: Vec<&[u8]> = buffers.iter().map(Vec::as_slice).collect();
    let linked = link_units(&slices, &WorkspacePolicy::default())?;
    Ok(LinkOutput {
        world_digest: linked.world_digest.to_string(),
        package_count: linked.metrics.packages,
        port_count: linked.metrics.total_ports,
        conservation_net_count: linked.metrics.conservation_nets,
        hot_bytes_read: linked.metrics.hot_bytes_read,
        total_input_bytes: linked.metrics.total_input_bytes,
    })
}
