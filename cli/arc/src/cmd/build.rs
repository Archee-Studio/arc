use std::fmt::Write as _;

use arc_compiler::air::SemVer;
use arc_cad::ecad::pcb::{emit_copper_gerber, emit_excellon, emit_kicad_pcb, emit_outline_gerber};
use arc_cad::robotics::{emit_mjcf, emit_sdf, emit_urdf};
use arc_compiler::check::compile_unit;
use arc_compiler::lint::{LintConfig, lint_named_file};
use arc_sys::io::Severity;
use arc_compiler::emit::{EmitInput, EmitRegistry, PackageSummary, SolvedParam, ViewKind};
use arc_compiler::link::{WorkspacePolicy, link_units};
use arc_cad::mcad::{
    dummy_box_solid_with_extent, emit_3mf_model, emit_iges, emit_ply_ascii, emit_step_solid,
    encode_obj, encode_stl_binary,
};
use arc_kernel::mesh::TessOptions;
use arc_compiler::solve::{Equation, EquationSystem, SolveExpr, solve_system};
use arc_sys::fs::Fs;
use arc_kernel::units::Dims;

use crate::args::{BuildArgs, GlobalOpts};
use crate::cmd::core::cmd_link;
use crate::cmd::inspect::{ExportOpts, cmd_export};
use crate::cmd::judge::judge;
use crate::cmd::samples::{emit_default_gcode, sample_board, sample_robot};
use crate::error::{DriveError, EXIT_FAIL};
use crate::files::{join_path, pkg_name_from_path, read_utf8, resolve_primary_arcl};
use crate::render::{CliOutput, OutputFormat, json_escape};
use crate::scene::focus_2d::{FocusOpts, apply_focus_to_svg, try_render_2d_svg};

#[derive(Clone, Copy, Debug)]
pub struct BuildOpts<'a> {
    pub path: Option<&'a str>,
    pub emit_list: &'a [String],
    pub out_dir: &'a str,
    pub profile: &'a str,
    pub focus: FocusOpts<'a>,
    pub drawing_backend: Option<&'a str>,
    pub release: bool,
}

pub fn cmd_build_args(
    fs: &mut dyn Fs,
    args: &BuildArgs,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let emit: Vec<String> = args.emit.iter().map(|t| canonical_target(t)).collect();
    let focus = FocusOpts { query: args.focus.as_deref(), width_px: args.focus_width };
    let path = args.units.first().map(String::as_str);
    if emit.iter().any(|t| t == "air") {
        return build_air(fs, args, global);
    }
    if let Some(dest) = args.into.as_deref() {
        let name = dest.rsplit('/').next().unwrap_or(dest);
        let format = emit
            .first()
            .map(String::as_str)
            .or_else(|| name.rsplit_once('.').map(|(_, e)| e))
            .map_or_else(|| "step".to_owned(), str::to_ascii_lowercase);
        let file = resolve_primary_arcl(fs, path)?;
        let warnings = if args.release || is_sheet_target(&format) {
            sheet_reasons(fs, &file, &read_utf8(fs, &file)?)?
        } else {
            Vec::new()
        };
        if args.release && !warnings.is_empty() {
            return Ok(refused(&file, &warnings, global));
        }
        let mut out = cmd_export(
            fs,
            ExportOpts {
                file: &file,
                dest,
                format_ext: &format,
                focus,
                drawing_backend: args.drawing_backend.as_deref(),
            },
            global,
        )?;
        for reason in warnings {
            let _w = writeln!(&mut out.stderr, "warning: {reason}");
        }
        return Ok(out);
    }
    cmd_build(
        fs,
        BuildOpts {
            path,
            emit_list: &emit,
            out_dir: args.out_dir.as_deref().unwrap_or("target/arc"),
            profile: &args.profile,
            focus,
            drawing_backend: args.drawing_backend.as_deref(),
            release: args.release,
        },
        global,
    )
}

fn canonical_target(raw: &str) -> String {
    match raw.to_ascii_lowercase().as_str() {
        "stp" => "step".to_owned(),
        "igs" => "iges".to_owned(),
        other => other.to_owned(),
    }
}

fn build_air(
    fs: &mut dyn Fs,
    args: &BuildArgs,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let dest = match args.out_dir.as_deref() {
        Some(file) if file.ends_with(".air") => file.to_owned(),
        dir => {
            let first = args.units.first().map_or("unit", String::as_str);
            join_path(dir.unwrap_or("target/arc"), &format!("{}.air", pkg_name_from_path(first)))
        }
    };
    cmd_link(fs, &args.units, Some(&dest), args.eco.as_deref(), global)
}

pub fn cmd_build(
    fs: &mut dyn Fs,
    opts: BuildOpts<'_>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let BuildOpts { path, emit_list, out_dir, profile, focus, drawing_backend, release } = opts;
    let backend = crate::sheet::parse_backend(drawing_backend)?;
    let file = resolve_primary_arcl(fs, path)?;
    let source = read_utf8(fs, &file)?;
    let pkg = pkg_name_from_path(&file);
    let unit = compile_unit(&pkg, SemVer::new(0, 1, 0), &[(file.as_str(), source.as_str())])?;
    let unit_bytes = unit.packet.bytes.clone();
    let linked = link_units(&[unit_bytes.as_slice()], &WorkspacePolicy::default())?;

    let writes_sheet = emit_list.iter().any(|t| is_sheet_target(t));
    let warnings = if release || writes_sheet {
        sheet_reasons(fs, &file, &source)?
    } else {
        Vec::new()
    };
    if release && !warnings.is_empty() {
        return Ok(refused(&file, &warnings, global));
    }

    let mut sys = EquationSystem::new();
    sys.add_var("scale_ref", Dims::LENGTH, 0.01, 10.0);
    sys.eqs.push(Equation::new(
        "identity",
        SolveExpr::Var("scale_ref".to_owned()),
        SolveExpr::Const { val: 0.1, dims: Dims::LENGTH },
    ));
    let solved = solve_system(&sys)?;
    let solved_len = solved.vars.first().map_or(0.1, |v| v.value);

    let pkg_summary = PackageSummary {
        name: pkg.clone(),
        version: SemVer::new(0, 1, 0),
        seal_id: unit.seal_id,
        body_id: unit.body_id,
    };
    let solved_params = vec![SolvedParam {
        name: "scale_ref".to_owned(),
        value: solved_len,
        unit: "m".to_owned(),
        dims: arc_compiler::air::Dims::LENGTH,
    }];
    let emit_input = EmitInput {
        design_name: &pkg,
        packages: &[pkg_summary],
        linked: &linked,
        solved_params: &solved_params,
        wat_functions: &[],
    };

    let mut notes: Vec<String> = Vec::new();
    let mut written: Vec<(String, usize, String)> = Vec::new();
    let mut record = |fs_ref: &mut dyn Fs, name: &str, bytes: &[u8]| -> Result<(), DriveError> {
        let dest = join_path(out_dir, name);
        fs_ref.write_atomic(&dest, bytes)?;
        let digest = blake3::hash(bytes).to_hex().to_string();
        written.push((dest, bytes.len(), digest));
        Ok(())
    };

    let registry = EmitRegistry::with_builtins();
    let mut core_views = Vec::new();
    let mut dossier_targets = Vec::new();
    let mut extra_targets = Vec::new();
    let mut sheets = Vec::new();

    for target in emit_list {
        match target.as_str() {
            "ir" => core_views.push(ViewKind::Ir),
            "bom" => core_views.push(ViewKind::Bom),
            "dossier" | "doc" => core_views.push(ViewKind::Doc),
            "wat" | "wasm" => core_views.push(ViewKind::Wasm),
            "typst" | "latex" => dossier_targets.push(target.as_str()),
            "stl" | "obj" | "glb" | "step" | "iges" | "3mf" | "ply"
            | "gcode" | "gerber" | "excellon" | "kicad" | "urdf" | "sdf" | "mjcf" => {
                extra_targets.push(target.as_str());
            }
            other if is_sheet_target(other) => sheets.push(other),
            other => {
                return Err(DriveError::Usage(format!(
                    "unsupported --emit target `{other}`"
                )));
            }
        }
    }

    if !core_views.is_empty() {
        let set = registry.emit_views(&core_views, &emit_input)?;
        for art in set.artifacts {
            record(fs, &art.rel_path, &art.bytes)?;
        }
    }

    if !sheets.is_empty() {
        let only_svg = sheets.iter().all(|kind| *kind == "svg");
        let svg_2d = if only_svg { try_render_2d_svg(&source)? } else { None };
        if let Some((raw_svg, mut sheet_notes)) = svg_2d {
            let (svg, zoom) = apply_focus_to_svg(&raw_svg, focus)?;
            if let Some(z) = zoom {
                sheet_notes.push(format!(
                    "focused `{}` -> matched {:?}, viewBox=({:.2}, {:.2}, {:.2}, {:.2})",
                    z.query, z.matched_names, z.viewbox.0, z.viewbox.1, z.viewbox.2, z.viewbox.3
                ));
            }
            record(fs, &format!("{pkg}.svg"), svg.as_bytes())?;
            notes = sheet_notes;
        } else {
            let model = crate::sheet::load(fs, &file)?;
            let more: Vec<(String, arc_paper::Drawing)> = model
                .pages()?
                .into_iter()
                .map(|(name, page)| (name, page.draw()))
                .collect();
            let drawing = model.draw();
            let mut sheet_notes = drawing.notes.clone();
            for (name, page) in &more {
                sheet_notes.extend(page.notes.iter().map(|note| format!("{name}: {note}")));
            }
            for kind in sheets {
                if kind == "svg" && focus.query.is_some() {
                    let (svg, zoom) = apply_focus_to_svg(&drawing.svg(), focus)?;
                    if let Some(z) = zoom {
                        sheet_notes.push(format!(
                            "focused `{}` -> matched {:?}, viewBox=({:.2}, {:.2}, {:.2}, {:.2})",
                            z.query, z.matched_names, z.viewbox.0, z.viewbox.1, z.viewbox.2, z.viewbox.3
                        ));
                    }
                    record(fs, &format!("{pkg}.svg"), svg.as_bytes())?;
                } else {
                    let ext = crate::sheet::sheet_extension(kind);
                    let bytes = if kind == "pdf" {
                        let pages: Vec<&arc_paper::Drawing> =
                            more.iter().map(|(_, page)| page).collect();
                        drawing.pdf_with(&pages)?
                    } else {
                        crate::sheet::encode_with_engine(&drawing, kind, backend)?
                    };
                    record(fs, &format!("{pkg}.{ext}"), &bytes)?;
                    if arc_paper::DrawingFormat::parse_emit_target(kind).is_some() {
                        let resolved = arc_paper::resolve_backend(backend);
                        sheet_notes.push(format!("drawing_backend={}", resolved.as_str()));
                    }
                }
                if kind != "pdf" {
                    let ext = crate::sheet::sheet_extension(kind);
                    for (name, page) in &more {
                        let bytes = crate::sheet::encode_with_engine(page, kind, backend)?;
                        record(fs, &format!("{pkg}.{name}.{ext}"), &bytes)?;
                    }
                }
            }
            notes = sheet_notes;
        }
    }

    for target in dossier_targets {
        match target {
            "typst" => {
                let typ = crate::scene::dossier::emit_typst_from_source(
                    &pkg,
                    linked.world_digest,
                    &source,
                )?;
                record(fs, &format!("{pkg}.typ"), typ.as_bytes())?;
            }
            "latex" => {
                let tex = crate::scene::dossier::emit_latex_from_source(
                    &pkg,
                    linked.world_digest,
                    &source,
                )?;
                record(fs, &format!("{pkg}.tex"), tex.as_bytes())?;
            }
            _ => {}
        }
    }

    if !extra_targets.is_empty() && arc_paper::drawable(&source) {
        let model = crate::sheet::load(fs, &file)?;
        for kind in extra_targets.drain(..) {
            record(fs, &format!("{pkg}.{kind}"), &crate::sheet::solid(&model, &pkg, kind)?)?;
        }
    }

    if !extra_targets.is_empty() {
        let (arena, solid_id, mesh) = dummy_box_solid_with_extent(&pkg, solved_len)?;

        for target in extra_targets {
            match target {
                "stl" => {
                    let data = encode_stl_binary(&pkg, &mesh)?;
                    record(fs, &format!("{pkg}.stl"), &data)?;
                }
                "obj" => {
                    let data = encode_obj(&pkg, &mesh)?;
                    record(fs, &format!("{pkg}.obj"), data.as_bytes())?;
                }
                "glb" => {
                    let data = crate::scene::emit_glb_from_source(&pkg, &file, &source, &mesh)?;
                    record(fs, &format!("{pkg}.glb"), &data)?;
                }
                "step" => {
                    let step = emit_step_solid(&pkg, &arena, solid_id, TessOptions::default())?;
                    record(fs, &format!("{pkg}.step"), step.as_bytes())?;
                }
                "iges" => {
                    let iges = emit_iges(&pkg, &arena, solid_id)?;
                    record(fs, &format!("{pkg}.igs"), iges.as_bytes())?;
                }
                "3mf" => {
                    let m = emit_3mf_model(&pkg, &mesh)?;
                    record(fs, &format!("{pkg}.3mf"), m.as_bytes())?;
                }
                "ply" => {
                    let ply = emit_ply_ascii(&mesh)?;
                    record(fs, &format!("{pkg}.ply"), ply.as_bytes())?;
                }
                "gcode" => {
                    let gcode = emit_default_gcode(&pkg, solved_len)?;
                    record(fs, &format!("{pkg}.gcode"), gcode.as_bytes())?;
                }
                "gerber" => {
                    let board = sample_board(&pkg)?;
                    let outline = emit_outline_gerber(&board)?;
                    let copper = emit_copper_gerber(&board, "F.Cu")?;
                    record(fs, "edge_cuts.gbr", outline.as_bytes())?;
                    record(fs, "F.Cu.gbr", copper.as_bytes())?;
                }
                "excellon" => {
                    let board = sample_board(&pkg)?;
                    let drl = emit_excellon(&board)?;
                    record(fs, "drill.drl", drl.as_bytes())?;
                }
                "kicad" => {
                    let board = sample_board(&pkg)?;
                    let kicad = emit_kicad_pcb(&board)?;
                    record(fs, &format!("{pkg}.kicad_pcb"), kicad.as_bytes())?;
                }
                "urdf" => {
                    let model = sample_robot(&pkg, solved_len)?;
                    let urdf = emit_urdf(&model)?;
                    record(fs, &format!("{pkg}.urdf"), urdf.as_bytes())?;
                }
                "sdf" => {
                    let model = sample_robot(&pkg, solved_len)?;
                    let sdf = emit_sdf(&model)?;
                    record(fs, &format!("{pkg}.sdf"), sdf.as_bytes())?;
                }
                "mjcf" => {
                    let model = sample_robot(&pkg, solved_len)?;
                    let mjcf = emit_mjcf(&model)?;
                    record(fs, &format!("{pkg}.mjcf"), mjcf.as_bytes())?;
                }
                _ => {}
            }
        }
    }

    if global.format == OutputFormat::Json {
        let items: Vec<String> = written
            .iter()
            .map(|(p, len, dig)| {
                format!(
                    "{{\"path\":{},\"bytes\":{len},\"blake3\":{}}}",
                    json_escape(p),
                    json_escape(dig)
                )
            })
            .collect();
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"profile\":{},\"world_digest\":{},\"artifacts\":[{}],\"warnings\":[{}]}}\n",
            json_escape(profile),
            json_escape(&linked.world_digest.to_string()),
            items.join(","),
            json_list(&warnings)
        )));
    }
    let mut out = format!(
        "built `{pkg}` ({profile}) -> {} artifact(s), world_digest={}\n",
        written.len(),
        linked.world_digest
    );
    for (p, len, dig) in written {
        let short = dig.get(..12).unwrap_or(&dig);
        let _w = writeln!(&mut out, "  {p} ({len} bytes, blake3:{short})");
    }
    for note in notes {
        let _w = writeln!(&mut out, "  note: {note}");
    }
    let mut errs = String::new();
    for reason in warnings {
        let _w = writeln!(&mut errs, "warning: {reason}");
    }
    Ok(CliOutput::fail(0, out, errs))
}

fn is_sheet_target(target: &str) -> bool {
    matches!(
        target,
        "svg" | "dxf" | "dxf-binary" | "dxf-r12"
            | "dwg" | "dwg-r2018" | "dwg-r2013" | "dwg-r2010" | "dwg-r2007" | "dwg-r2004" | "dwg-r2000"
            | "pdf" | "png"
    )
}

fn sheet_reasons(fs: &dyn Fs, file: &str, source: &str) -> Result<Vec<String>, DriveError> {
    let mut reasons: Vec<String> = lint_named_file(file, source, &LintConfig::new())
        .findings
        .iter()
        .filter(|f| f.diagnostic.severity == Severity::Error)
        .map(|f| format!("{}: {}", f.rule.code(), f.diagnostic.message))
        .collect();
    if arc_paper::drawable(source) {
        reasons.extend(judge(&crate::sheet::load(fs, file)?.draw()));
    }
    Ok(reasons)
}

fn json_list(items: &[String]) -> String {
    items.iter().map(|s| json_escape(s)).collect::<Vec<_>>().join(",")
}

fn refused(file: &str, reasons: &[String], global: &GlobalOpts) -> CliOutput {
    let mut errs = String::new();
    for reason in reasons {
        let _w = writeln!(&mut errs, "error: sheet refused: {reason}");
    }
    let out = if global.format == OutputFormat::Json {
        format!(
            "{{\"ok\":false,\"file\":{},\"reasons\":[{}]}}\n",
            json_escape(file),
            json_list(reasons)
        )
    } else {
        String::new()
    };
    CliOutput::fail(EXIT_FAIL, out, errs)
}
