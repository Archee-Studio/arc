use std::collections::{BTreeMap, BTreeSet};

use arc_compiler::air::{Digest, Dims, EffectProvide, SemVer};
use arc_compiler::check::compile_unit;
use arc_paper::drawn;
use arc_compiler::emit::{EmitInput, EmitRegistry, PackageSummary, SolvedParam, ViewKind};
use arc_compiler::link::{WorkspacePolicy, link_units};
use arc_cad::mcad::{skins, write_solids};
use arc_machine::{Machine, machine};
use arc_sys::fs::Fs;

use crate::error::ApiError;
use crate::types::{EmitOutput, EmitView, EmittedArtifact, LinkOutput};

const DEFAULT_PART_EXTENT_M: f64 = 0.1;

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
    view: EmitView,
    out_dir: &str,
    rel_path: &str,
    bytes: &[u8],
) -> Result<EmittedArtifact, ApiError> {
    let path = join_out_path(out_dir, rel_path);
    fs.write_atomic(&path, bytes)?;
    let blake3_hex = blake3::hash(bytes).to_hex().to_string();
    Ok(EmittedArtifact {
        view,
        path,
        bytes_len: bytes.len(),
        blake3_hex,
    })
}

fn core_view_kind(view: EmitView) -> Option<ViewKind> {
    match view {
        EmitView::Ir => Some(ViewKind::Ir),
        EmitView::Bom => Some(ViewKind::Bom),
        EmitView::Dossier => Some(ViewKind::Doc),
        EmitView::Wat => Some(ViewKind::Wasm),
        EmitView::Stl
        | EmitView::Obj
        | EmitView::Glb
        | EmitView::Svg
        | EmitView::Dxf
        | EmitView::Step => None,
    }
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

fn shaped(
    name: &str,
    machine: Machine,
    views: &[EmitView],
) -> Result<BTreeMap<EmitView, Vec<u8>>, ApiError> {
    let mut out = BTreeMap::new();
    let solid = |view: &EmitView| {
        matches!(view, EmitView::Stl | EmitView::Obj | EmitView::Glb | EmitView::Step)
    };
    let sheet = |view: &EmitView| matches!(view, EmitView::Svg | EmitView::Dxf);
    if views.iter().any(solid) {
        let parts = skins(&machine.bodies)?;
        let material = |path: &str| machine.design.root.stated(path, "material");
        for view in views.iter().copied().filter(solid) {
            let _old = out.insert(view, write_solids(view.as_str(), name, &parts, &material)?);
        }
    }
    if views.iter().any(sheet) {
        let drawing = drawn(machine)?.draw();
        for view in views.iter().copied().filter(sheet) {
            let bytes = if view == EmitView::Dxf {
                drawing.dxf()?
            } else {
                drawing.svg().into_bytes()
            };
            let _old = out.insert(view, bytes);
        }
    }
    Ok(out)
}

pub(crate) fn run_emit_views<F: Fs>(
    fs: &mut F,
    name: &str,
    source: &str,
    out_dir: &str,
    views: &[EmitView],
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
    let unit_bytes = unit.packet.bytes.clone();
    let policy = ambient_emit_policy(&unit.checked.needs, &unit.checked.provides);
    let linked = link_units(&[unit_bytes.as_slice()], &policy)?;

    let pkg_summary = PackageSummary {
        name: name.to_owned(),
        version: SemVer::new(0, 1, 0),
        seal_id: unit.seal_id,
        body_id: unit.body_id,
    };
    let solved_params = [SolvedParam {
        name: "scale_ref".to_owned(),
        value: DEFAULT_PART_EXTENT_M,
        unit: "m".to_owned(),
        dims: Dims::LENGTH,
    }];
    let emit_input = EmitInput {
        design_name: name,
        packages: &[pkg_summary],
        linked: &linked,
        solved_params: &solved_params,
        wat_functions: &[],
    };

    let registry = EmitRegistry::with_builtins();
    let mut seen = BTreeSet::new();
    let mut artifacts = Vec::new();
    let made: BTreeMap<EmitView, Vec<u8>> = if views.iter().any(|view| core_view_kind(*view).is_none()) {
        let read = |path: &str| {
            if path == file_name {
                return Some(source.to_owned());
            }
            String::from_utf8(fs.read(path).ok()?).ok()
        };
        shaped(name, machine(&file_name, &read, None)?, views)?
    } else {
        BTreeMap::new()
    };

    for &view in views {
        if !seen.insert(view) {
            continue;
        }
        if let Some(kind) = core_view_kind(view) {
            let set = registry.emit_views(&[kind], &emit_input)?;
            for art in &set.artifacts {
                artifacts.push(write_artifact(fs, view, out_dir, &art.rel_path, &art.bytes)?);
            }
            continue;
        }

        if let Some(bytes) = made.get(&view) {
            artifacts.push(write_artifact(fs, view, out_dir, &format!("{name}.{view}"), bytes)?);
        }
    }

    Ok(EmitOutput {
        world_digest: linked.world_digest.to_string(),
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
