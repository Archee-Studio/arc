use std::collections::BTreeSet;

use arc_air::{Digest, Dims, EffectProvide, SemVer};
use arc_check::compile_unit;
use arc_paper::plain::{ProjectionKind, SheetSize, compose_sheet, encode_dxf, encode_svg};
use arc_emit::{EmitInput, EmitRegistry, PackageSummary, SolvedParam, ViewKind};
use arc_geom::{BrepArena, Transform3, Vec3};
use arc_link::{WorkspacePolicy, link_units};
use arc_mcad::{emit_step_solid, encode_obj, encode_stl_binary};
use arc_mesh::{TessOptions, tessellate_solid};
use arc_sys_fs::Fs;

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
    let mut geom_cache: Option<(BrepArena, arc_geom::SolidId, arc_mesh::TriMesh)> = None;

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

        if geom_cache.is_none() {
            let mut arena = BrepArena::new();
            let solid_id = arena.make_box(
                name,
                Vec3::new(
                    DEFAULT_PART_EXTENT_M,
                    DEFAULT_PART_EXTENT_M,
                    DEFAULT_PART_EXTENT_M * 0.5,
                ),
                Transform3::IDENTITY,
            )?;
            let mesh = tessellate_solid(&arena, solid_id, TessOptions::default())?;
            geom_cache = Some((arena, solid_id, mesh));
        }

        let Some((arena, solid_id, mesh)) = geom_cache.as_ref() else {
            return Err(ApiError::InvalidInput {
                context: "failed to initialize geometry cache",
            });
        };

        match view {
            EmitView::Stl => {
                let data = encode_stl_binary(name, mesh)?;
                artifacts.push(write_artifact(
                    fs,
                    view,
                    out_dir,
                    &format!("{name}.stl"),
                    &data,
                )?);
            }
            EmitView::Obj => {
                let data = encode_obj(name, mesh)?;
                artifacts.push(write_artifact(
                    fs,
                    view,
                    out_dir,
                    &format!("{name}.obj"),
                    data.as_bytes(),
                )?);
            }
            EmitView::Glb => {
                let data = crate::glb_scene::emit_glb_from_source(name, &file_name, source, mesh)?;
                artifacts.push(write_artifact(
                    fs,
                    view,
                    out_dir,
                    &format!("{name}.glb"),
                    &data,
                )?);
            }
            EmitView::Svg => {
                let layout = compose_sheet(
                    name,
                    "ISO 5455",
                    linked.world_digest,
                    mesh,
                    SheetSize::A3,
                    ProjectionKind::ThirdAngleAsme,
                )?;
                let data = encode_svg(&layout);
                artifacts.push(write_artifact(
                    fs,
                    view,
                    out_dir,
                    &format!("{name}.svg"),
                    data.as_bytes(),
                )?);
            }
            EmitView::Dxf => {
                let layout = compose_sheet(
                    name,
                    "ISO 5455",
                    linked.world_digest,
                    mesh,
                    SheetSize::A3,
                    ProjectionKind::ThirdAngleAsme,
                )?;
                let data = encode_dxf(&layout);
                artifacts.push(write_artifact(
                    fs,
                    view,
                    out_dir,
                    &format!("{name}.dxf"),
                    data.as_bytes(),
                )?);
            }
            EmitView::Step => {
                let data = emit_step_solid(name, arena, *solid_id, TessOptions::default())?;
                artifacts.push(write_artifact(
                    fs,
                    view,
                    out_dir,
                    &format!("{name}.step"),
                    data.as_bytes(),
                )?);
            }
            EmitView::Ir | EmitView::Bom | EmitView::Dossier | EmitView::Wat => {}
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
