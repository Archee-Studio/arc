use std::fmt::Write as _;

use arc_compiler::lint::{pin_norm_edition, rename_ident_tokens, settle_assumption};
use arc_cad::mcad::{
    CadFormat, FormatProbe, dummy_box_solid, emit_3mf_model, emit_iges, emit_ply_ascii,
    emit_step_solid, lift_ply_ascii, lift_step, look_iges, look_step, parse_3mf_model, parse_xyz,
};
use arc_kernel::mesh::TessOptions;
use arc_compiler::syntax::{ItemKind, OriginKind, Stmt, parse};
use arc_sys::fs::Fs;

use crate::args::GlobalOpts;
use crate::cmd::show::collect_part_info;
use crate::error::DriveError;
use crate::files::{collect_arcl_files, ident_from_path, pkg_name_from_path, read_bytes, read_utf8};
use crate::render::{CliOutput, OutputFormat, json_escape};
use crate::scene::focus_2d::{FocusOpts, apply_focus_to_svg, render_svg_for_source};

#[derive(Clone, Copy, Debug)]
pub struct MapOpts {
    pub deps: bool,
    pub ports: bool,
    pub assumptions: bool,
    pub outline: bool,
    pub docs: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ExportOpts<'a> {
    pub file: &'a str,
    pub in_place: bool,
    pub format_ext: Option<&'a str>,
    pub out_path: Option<&'a str>,
    pub focus: FocusOpts<'a>,
    pub drawing_backend: Option<&'a str>,
}

#[derive(Clone, Copy, Debug)]
pub struct RewriteOpts<'a> {
    pub pass: &'a str,
    pub body: Option<&'a str>,
    pub code: Option<&'a str>,
    pub edition: Option<&'a str>,
    pub binding: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub from: Option<&'a str>,
    pub to: Option<&'a str>,
    pub apply: bool,
    pub dry_run: bool,
}

pub fn cmd_map(
    fs: &dyn Fs,
    paths: &[String],
    opts: MapOpts,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let MapOpts { deps, ports, assumptions, outline, docs } = opts;
    let files = collect_arcl_files(fs, paths)?;
    let show_all = !deps && !ports && !assumptions && !outline && !docs;
    let mut out = String::new();
    let mut items_json = Vec::new();

    for file in &files {
        let source = read_utf8(fs, file)?;
        let parsed = parse(&source);
        let file_docs = parsed.file.module_docs.clone();
        let mut file_deps = Vec::new();
        let mut file_ports = Vec::new();
        let mut file_assumptions = Vec::new();
        let mut file_outline = Vec::new();

        for item in &parsed.file.items {
            match &item.kind {
                ItemKind::Use(u) => {
                    file_deps.push(u.path.segments.join("."));
                }
                ItemKind::Unit(u) => file_outline.push(format!("unit {}", u.name)),
                ItemKind::Part(p) => {
                    file_outline.push(format!("part {}", p.name));
                    for prm in &p.params {
                        if let Some(org) = &prm.origin
                            && org.kind == OriginKind::Assumed
                        {
                            file_assumptions.push(format!("{}.{}", p.name, prm.name));
                        }
                    }
                    collect_part_info(&p.name, &p.members, &mut file_ports, &mut file_assumptions);
                }
                ItemKind::Port(pd) => file_outline.push(format!("port {}", pd.name)),
                ItemKind::Fn(f) => {
                    file_outline.push(format!("fn {}", f.name));
                    for prm in &f.params {
                        if let Some(o) = &prm.origin
                            && o.kind == OriginKind::Assumed
                        {
                            file_assumptions.push(format!("{}.{}", f.name, prm.name));
                        }
                    }
                }
                ItemKind::Type(t) => file_outline.push(format!("type {}", t.name)),
                ItemKind::Enum(e) => file_outline.push(format!("enum {}", e.name)),
                ItemKind::Trait(t) => file_outline.push(format!("trait {}", t.name)),
                ItemKind::Layer(l) => file_outline.push(format!("layer {}", l.name)),
                ItemKind::Invariant(i) => {
                    file_outline.push(format!("invariant {}", i.name));
                    if let Some(o) = &i.origin
                        && o.kind == OriginKind::Assumed
                    {
                        file_assumptions.push(format!("invariant {}", i.name));
                    }
                }
                ItemKind::Prop(p) => {
                    file_outline.push(format!("prop {}", p.name));
                    if let Some(o) = &p.origin
                        && o.kind == OriginKind::Assumed
                    {
                        file_assumptions.push(format!("prop {}", p.name));
                    }
                }
                ItemKind::Spec(s) => {
                    file_outline.push(format!("spec {}", s.name));
                    if s.header_origin.as_ref().is_some_and(|o| o.kind == OriginKind::Assumed)
                        || s.origin.as_ref().is_some_and(|o| o.kind == OriginKind::Assumed)
                    {
                        file_assumptions.push(format!("spec {}", s.name));
                    }
                    for inv in &s.invariants {
                        if inv.origin.as_ref().is_some_and(|o| o.kind == OriginKind::Assumed) {
                            file_assumptions.push(format!("{}.invariant", s.name));
                        }
                    }
                }
                ItemKind::Test(t) => {
                    file_outline.push(format!("test {}", t.name));
                    for prm in &t.params {
                        if let Some(o) = &prm.origin
                            && o.kind == OriginKind::Assumed
                        {
                            file_assumptions.push(format!("{}.{}", t.name, prm.name));
                        }
                    }
                    for stmt in &t.body {
                        match stmt {
                            Stmt::Let { name, origin: Some(o), .. }
                                if o.kind == OriginKind::Assumed =>
                            {
                                file_assumptions.push(format!("{}.{name}", t.name));
                            }
                            Stmt::Invariant { origin: Some(o), .. }
                                if o.kind == OriginKind::Assumed =>
                            {
                                file_assumptions.push(format!("{}.invariant", t.name));
                            }
                            _ => {}
                        }
                    }
                }
                ItemKind::Package(_) | ItemKind::Workspace(_) => {}
            }
        }

        if global.format == OutputFormat::Json {
            let enc = |xs: &[String]| -> String {
                xs.iter().map(|s| json_escape(s)).collect::<Vec<_>>().join(",")
            };
            items_json.push(format!(
                "{{\"file\":{},\"docs\":[{}],\"deps\":[{}],\"ports\":[{}],\"assumptions\":[{}],\"outline\":[{}]}}",
                json_escape(file),
                enc(&file_docs),
                enc(&file_deps),
                enc(&file_ports),
                enc(&file_assumptions),
                enc(&file_outline),
            ));
        } else {
            let _w = writeln!(&mut out, "{file}");
            if (show_all || docs) && !file_docs.is_empty() {
                let _w = writeln!(&mut out, "  docs: {}", file_docs.join(" "));
            }
            if (show_all || outline) && !file_outline.is_empty() {
                let _w = writeln!(&mut out, "  outline: {}", file_outline.join(", "));
            }
            if (show_all || deps) && !file_deps.is_empty() {
                let _w = writeln!(&mut out, "  deps: {}", file_deps.join(", "));
            }
            if (show_all || ports) && !file_ports.is_empty() {
                let _w = writeln!(&mut out, "  ports: {}", file_ports.join(", "));
            }
            if (show_all || assumptions) && !file_assumptions.is_empty() {
                let _w = writeln!(&mut out, "  assumptions: {}", file_assumptions.join(", "));
            }
        }
    }

    if global.format == OutputFormat::Json {
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"files\":[{}]}}\n",
            items_json.join(",")
        )));
    }
    Ok(CliOutput::ok(out))
}

fn is_cad_sheet(file: &str, bytes: &[u8]) -> bool {
    let lower = file.to_ascii_lowercase();
    lower.ends_with(".dxf") || lower.ends_with(".dwg") || bytes.get(..4) == Some(b"AC10".as_slice())
}

fn import_cad_sheet(
    file: &str,
    bytes: &[u8],
    dry_run: bool,
    report: bool,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let prov = arc_paper::codec::read_provenance_bytes(bytes)?;
    let kind_name = if bytes.get(..4) == Some(b"AC10".as_slice()) { "dwg" } else { "dxf" };
    if global.format == OutputFormat::Json {
        let parts_j: Vec<String> = prov
            .parts
            .iter()
            .map(|p| {
                let kinds_j: Vec<String> = p
                    .kinds
                    .iter()
                    .map(|(k, c)| format!("{}:{c}", json_escape(k)))
                    .collect();
                format!(
                    "{{\"part\":{},\"view_index\":{},\"group\":{},\"entities\":{},\"kinds\":{{{}}},\"low\":[{:.3},{:.3}],\"high\":[{:.3},{:.3}]}}",
                    json_escape(&p.part),
                    p.view_index,
                    json_escape(&p.group_name),
                    p.entity_count,
                    kinds_j.join(","),
                    p.low.first().copied().unwrap_or(0.0),
                    p.low.get(1).copied().unwrap_or(0.0),
                    p.high.first().copied().unwrap_or(0.0),
                    p.high.get(1).copied().unwrap_or(0.0),
                )
            })
            .collect();
        let layers_j: Vec<String> = prov
            .layers
            .iter()
            .map(|(k, c)| format!("{}:{c}", json_escape(k)))
            .collect();
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"format\":{},\"dry_run\":{dry_run},\"report\":{report},\"units\":{},\"imported_entities\":{},\"skipped_entities\":0,\"layers\":{{{}}},\"parts\":[{}]}}\n",
            json_escape(kind_name),
            json_escape(&prov.units),
            prov.entity_count,
            layers_j.join(","),
            parts_j.join(","),
        )));
    }
    let prefix = if dry_run { "import --dry-run" } else { "import" };
    let mut out = format!(
        "{prefix} {file} ({kind_name}): units={}, entities={}, layers={}, part pictures={}\n",
        prov.units,
        prov.entity_count,
        prov.layers.len(),
        prov.parts.len()
    );
    if report || !prov.parts.is_empty() {
        for p in &prov.parts {
            let kinds = p
                .kinds
                .iter()
                .map(|(k, c)| format!("{k} {c}"))
                .collect::<Vec<_>>()
                .join(", ");
            let _w = writeln!(
                &mut out,
                "  {} #{}: {} line(s) ({kinds})",
                p.part, p.view_index, p.entity_count
            );
        }
    }
    Ok(CliOutput::ok(out))
}

pub fn cmd_import(
    fs: &mut dyn Fs,
    file: &str,
    out_path: Option<&str>,
    dry_run: bool,
    report: bool,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let bytes = read_bytes(fs, file)?;
    if is_cad_sheet(file, &bytes) {
        return import_cad_sheet(file, &bytes, dry_run, report, global);
    }
    let fmt = FormatProbe::detect(file, &bytes);
    let text = String::from_utf8(bytes)
        .map_err(|err| DriveError::Io(format!("invalid UTF-8 in `{file}`: {err}")))?;

    let (kind_name, imported, skipped, summary) = match fmt {
        CadFormat::Step => {
            if dry_run {
                let info = look_step(&text)?;
                ("step", info.entity_count, 0_usize, format!("schema={}, entities={}, points={}", info.schema, info.entity_count, info.cartesian_point_count))
            } else {
                let lifted = lift_step(&text)?;
                (
                    "step",
                    lifted.report.lifted_entities,
                    lifted.report.skipped_entities.len(),
                    format!("tris={}, verts={}", lifted.mesh.triangle_count(), lifted.mesh.vertex_count()),
                )
            }
        }
        CadFormat::Iges => {
            let info = look_iges(&text)?;
            ("iges", info.directory_entries, 0_usize, format!("directory_entries={}, points={}", info.directory_entries, info.point_count))
        }
        CadFormat::Ply => {
            let ply = lift_ply_ascii(&text)?;
            ("ply", ply.vertex_count.saturating_add(ply.face_count), 0_usize, format!("verts={}, faces={}", ply.vertex_count, ply.face_count))
        }
        CadFormat::Xyz => {
            let (_pts, stats) = parse_xyz(&text, 3.0)?;
            ("xyz", stats.point_count, 0_usize, format!("points={}", stats.point_count))
        }
        CadFormat::ThreeMf => {
            let model = parse_3mf_model(&text)?;
            ("3mf", model.mesh.triangle_count(), 0_usize, format!("unit={}, tris={}", model.unit, model.mesh.triangle_count()))
        }
        CadFormat::Unknown => {
            return Err(DriveError::Usage(format!("unsupported external format for `{file}`")));
        }
    };

    if !dry_run
        && let Some(dest) = out_path
    {
        let part_ident = ident_from_path(file);
        let origin_note = json_escape(&format!("imported from {file}"));
        let arcl = format!(
            "arcl 0.1.0\n\npub part {part_ident}_imported() {{\n    let source_format: str = \"{kind_name}\" given {origin_note}\n}}\n"
        );
        fs.write_atomic(dest, arcl.as_bytes())?;
    }

    if global.format == OutputFormat::Json {
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"format\":{},\"dry_run\":{dry_run},\"report\":{report},\"imported_entities\":{imported},\"skipped_entities\":{skipped},\"summary\":{}}}\n",
            json_escape(kind_name),
            json_escape(&summary)
        )));
    }
    let prefix = if dry_run { "import --dry-run" } else { "import" };
    Ok(CliOutput::ok(format!(
        "{prefix} {file} ({kind_name}): imported={imported}, skipped={skipped} ({summary})\n"
    )))
}

pub fn cmd_export(
    fs: &mut dyn Fs,
    opts: ExportOpts<'_>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let ExportOpts { file, in_place, format_ext, out_path, focus, drawing_backend } = opts;
    let backend = crate::sheet::parse_backend(drawing_backend)?;
    let source = read_utf8(fs, file)?;
    let pkg = pkg_name_from_path(file);
    let inferred = if in_place {
        file.rsplit('/').next().unwrap_or(file).rsplit_once('.').map(|(_, e)| e)
    } else {
        None
    };
    let ext = format_ext
        .or(inferred)
        .unwrap_or("step")
        .trim_start_matches('.')
        .to_ascii_lowercase();
    let dest_ext = crate::sheet::sheet_extension(&ext);
    let dest = if in_place {
        file.to_owned()
    } else {
        out_path.map_or_else(|| format!("{pkg}.{dest_ext}"), str::to_owned)
    };

    let bytes = if ext == "svg" {
        let (raw_svg, _notes) = render_svg_for_source(fs, file, &source)?;
        let (svg, _zoom) = apply_focus_to_svg(&raw_svg, focus)?;
        svg.into_bytes()
    } else if arc_paper::DrawingFormat::parse_emit_target(&ext).is_some() || matches!(ext.as_str(), "pdf" | "png") {
        let drawing = crate::sheet::load(fs, file)?.draw();
        crate::sheet::encode_with_engine(&drawing, &ext, backend)?
    } else if arc_paper::drawable(&source) && matches!(ext.as_str(), "step" | "stp" | "stl" | "glb") {
        let canonical_ext = if ext == "stp" { "step" } else { ext.as_str() };
        let model = crate::sheet::load(fs, file)?;
        crate::sheet::solid(&model, &pkg, canonical_ext)?
    } else {
        let (arena, solid, mesh) = dummy_box_solid(&pkg)?;
        let text = match ext.as_str() {
            "step" | "stp" => emit_step_solid(&pkg, &arena, solid, TessOptions::default())?,
            "igs" | "iges" => emit_iges(&pkg, &arena, solid)?,
            "3mf" => emit_3mf_model(&pkg, &mesh)?,
            "ply" => emit_ply_ascii(&mesh)?,
            other => {
                return Err(DriveError::Usage(format!(
                    "unsupported export format `{other}` (step|iges|3mf|ply|svg|dxf|dwg|pdf|png)"
                )));
            }
        };
        text.into_bytes()
    };
    fs.write_atomic(&dest, &bytes)?;
    let digest = blake3::hash(&bytes).to_hex().to_string();

    if global.format == OutputFormat::Json {
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"format\":{},\"path\":{},\"in_place\":{in_place},\"bytes\":{},\"blake3\":{}}}\n",
            json_escape(&ext),
            json_escape(&dest),
            bytes.len(),
            json_escape(&digest)
        )));
    }
    Ok(CliOutput::ok(format!(
        "exported `{dest}` ({ext}, {} bytes, blake3:{})\n",
        bytes.len(),
        digest.get(..12).unwrap_or(&digest)
    )))
}

pub fn cmd_rewrite(
    fs: &mut dyn Fs,
    file: &str,
    opts: RewriteOpts<'_>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let RewriteOpts { pass, body, code, edition, binding, origin, from, to, apply, dry_run } = opts;
    let source = read_utf8(fs, file)?;
    let res = match pass {
        "pin-norm" => {
            let b = body.ok_or_else(|| DriveError::Usage("--pass pin-norm requires --body".to_owned()))?;
            let c = code.ok_or_else(|| DriveError::Usage("--pass pin-norm requires --code".to_owned()))?;
            let e = edition.ok_or_else(|| DriveError::Usage("--pass pin-norm requires --edition".to_owned()))?;
            pin_norm_edition(&source, b, c, e)?
        }
        "settle-assumption" => {
            let b = binding.ok_or_else(|| DriveError::Usage("--pass settle-assumption requires --binding".to_owned()))?;
            let o = origin.ok_or_else(|| DriveError::Usage("--pass settle-assumption requires --origin".to_owned()))?;
            settle_assumption(&source, b, o)?
        }
        "rename" => {
            let f = from.ok_or_else(|| DriveError::Usage("--pass rename requires --from".to_owned()))?;
            let t = to.ok_or_else(|| DriveError::Usage("--pass rename requires --to".to_owned()))?;
            rename_ident_tokens(&source, f, t)?
        }
        other => {
            return Err(DriveError::Usage(format!(
                "unknown rewrite pass `{other}` (pin-norm|settle-assumption|rename)"
            )));
        }
    };

    let changed = res.edit_count > 0;
    let will_apply = apply && !dry_run && changed;
    if will_apply {
        fs.write_atomic(file, res.rewritten.as_bytes())?;
    }

    if global.format == OutputFormat::Json {
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"pass\":{},\"file\":{},\"edits\":{},\"changed\":{changed},\"applied\":{will_apply}}}\n",
            json_escape(pass),
            json_escape(file),
            res.edit_count,
        )));
    }
    Ok(CliOutput::ok(format!(
        "rewrite {pass} {file}: {} edit(s), changed={changed}, applied={will_apply}\n",
        res.edit_count,
    )))
}
