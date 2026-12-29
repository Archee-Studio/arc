use std::fmt::Write as _;

use arc_compiler::air::SemVer;
use arc_cad::cam::{
    Allowance, FaceMillSpec, MaterialCuttingSpec, StockBox, Tool, ToolKind, Toolpath, emit_gcode,
    plan_face_milling, solve_cutting_params,
};
use arc_compiler::check::compile_unit;
use arc_cad::ecad::pcb::{
    Board, BoardOutline, CopperLayer, DrcRules, LayerClass, Net, Stackup, emit_copper_gerber,
    emit_excellon, emit_kicad_pcb, emit_outline_gerber,
};
use arc_compiler::emit::{EmitInput, EmitRegistry, PackageSummary, SolvedParam, ViewKind};
use arc_kernel::geom::{Aabb3, Transform3, Vec3};
use arc_compiler::link::{WorkspacePolicy, link_units};
use arc_cad::mcad::{
    dummy_box_solid_with_extent, emit_3mf_model, emit_iges, emit_ply_ascii, emit_step_solid,
    encode_obj, encode_stl_binary,
};
use arc_kernel::mesh::TessOptions;
use arc_cad::robotics::{
    GeomPlacement, Inertial, Joint, JointKind, JointLimits, Link, RobotModel, VisualGeom,
    emit_mjcf, emit_sdf, emit_urdf,
};
use arc_compiler::solve::{Equation, EquationSystem, SolveExpr, solve_system};
use arc_sys::fs::Fs;
use arc_kernel::units::Dims;

use crate::args::GlobalOpts;
use crate::error::DriveError;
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
}

pub fn cmd_build(
    fs: &mut dyn Fs,
    opts: BuildOpts<'_>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let BuildOpts { path, emit_list, out_dir, profile, focus, drawing_backend } = opts;
    let backend = crate::sheet::parse_backend(drawing_backend)?;
    let file = resolve_primary_arcl(fs, path)?;
    let source = read_utf8(fs, &file)?;
    let pkg = pkg_name_from_path(&file);
    let unit = compile_unit(&pkg, SemVer::new(0, 1, 0), &[(file.as_str(), source.as_str())])?;
    let unit_bytes = unit.packet.bytes.clone();
    let linked = link_units(&[unit_bytes.as_slice()], &WorkspacePolicy::default())?;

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
            "svg" | "dxf" | "dxf-binary" | "dxf-r12"
            | "dwg" | "dwg-r2018" | "dwg-r2013" | "dwg-r2010" | "dwg-r2007" | "dwg-r2004" | "dwg-r2000"
            | "pdf" | "png" => sheets.push(target.as_str()),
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
            "{{\"ok\":true,\"profile\":{},\"world_digest\":{},\"artifacts\":[{}]}}\n",
            json_escape(profile),
            json_escape(&linked.world_digest.to_string()),
            items.join(",")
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
    Ok(CliOutput::ok(out))
}

fn emit_default_gcode(pkg: &str, scale_m: f64) -> Result<String, DriveError> {
    let span_mm = (scale_m * 1000.0).max(10.0);
    let bounds = Aabb3::try_new(Vec3::new(0.0, 0.0, -5.0), Vec3::new(span_mm, span_mm, 0.0))?;
    let stock = StockBox::from_part_aabb(bounds, Allowance::new(2.0, 2.0, 0.0)?)?;
    let tool = Tool::new(Tool {
        number: 1,
        kind: ToolKind::Endmill,
        diameter_mm: 6.0,
        flutes: 4,
        flute_length_mm: 18.0,
        max_rpm: 12_000.0,
        surface_speed_m_min: 180.0,
        chip_load_mm: 0.05,
    })?;
    let op = plan_face_milling(
        "face",
        FaceMillSpec {
            stock,
            stepover_mm: 4.0,
            stepdown_mm: 1.0,
            safe_z: 10.0,
            lead_in_mm: 2.0,
            tool,
            params: solve_cutting_params(
                &tool,
                1.0,
                4.0,
                &MaterialCuttingSpec::new("Al6061-T6", 700.0, 15.0, 0.85)?,
            )?,
        },
    )?;
    let toolpath = Toolpath::new(pkg, 10.0, vec![op])?;
    let prog = emit_gcode(&toolpath, 3_000.0)?;
    Ok(prog.gcode)
}

fn sample_board(pkg: &str) -> Result<Board, DriveError> {
    Ok(Board {
        name: pkg.to_owned(),
        version: "0.1.0".to_owned(),
        outline: BoardOutline::rect(0.0, 0.0, 40.0, 30.0)?,
        stackup: Stackup {
            copper_layers: vec![CopperLayer {
                name: "F.Cu".to_owned(),
                index: 0,
                is_internal: false,
                copper_oz: 1.0,
                layer_class: LayerClass::ExternalUncoated,
            }],
            dielectrics: Vec::new(),
        },
        nets: vec![Net {
            name: "GND".to_owned(),
            peak_voltage_v: 5.0,
            max_current_a: 1.0,
            temp_rise_c: 10.0,
            min_width_override_mm: None,
        }],
        components: Vec::new(),
        vias: Vec::new(),
        traces: Vec::new(),
        diff_pairs: Vec::new(),
        rules: DrcRules::ipc_class3(),
    })
}

fn sample_robot(pkg: &str, scale_m: f64) -> Result<RobotModel, DriveError> {
    let len = scale_m.max(0.1);
    let links = vec![
        Link {
            name: "base".to_owned(),
            inertial: Some(Inertial::solid_box(1.0, Vec3::new(len, len, len), Vec3::ZERO)?),
            visual: Some(GeomPlacement {
                origin: Transform3::IDENTITY,
                geom: VisualGeom::Box {
                    size: Vec3::new(len, len, len),
                },
            }),
            collision: None,
        },
        Link {
            name: "arm".to_owned(),
            inertial: Some(Inertial::cylinder(0.5, len * 0.2, len, Vec3::ZERO)?),
            visual: Some(GeomPlacement {
                origin: Transform3::IDENTITY,
                geom: VisualGeom::Cylinder {
                    radius: len * 0.2,
                    length: len,
                },
            }),
            collision: None,
        },
    ];
    let joints = vec![Joint {
        name: "j1".to_owned(),
        kind: JointKind::Revolute,
        parent: "base".to_owned(),
        child: "arm".to_owned(),
        origin: Transform3::IDENTITY,
        axis: Vec3::UNIT_Z,
        secondary_axis: None,
        limits: Some(JointLimits {
            lower: -1.5,
            upper: 1.5,
            effort_nm: 10.0,
            velocity_rad_s: 2.0,
        }),
        actuator: None,
    }];
    Ok(RobotModel::serial(pkg, links, joints))
}
