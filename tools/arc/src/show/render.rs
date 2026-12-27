use std::path::Path;

use arc_cad::{
    Crop, compose, dwg, dxf, pdf, pdf_plot, pdf_plots, png, png_crop, png_plot, svg, svg_plot,
    svg_plot_colored, zoom_plot_png, zoom_png,
};
use arc_cad::{Inputs, Note, Sheet};
use arc_design::{Design, Node};
use arc_mesh::{brep, glb, gltf, step, step_ap242, stl, threemf};
use arc_solid::Body;
use arc_syntax::Lines as _;
use clap::ValueEnum;

use crate::Cause;
use crate::Outcome;
use crate::body::form::{Crossed, forms};
use crate::folder::cache::laid as store;
use crate::folder::find;
use crate::folder::project::{FsStore, LoadedProject};
use crate::gap::pull;
use crate::lift;

mod dossier;
mod package;
pub(crate) mod parts;
mod place;
mod set;
mod sim;
mod sim_pack;
mod source;
pub(crate) mod stock;
mod twin;
mod views;
mod write;

pub(crate) use dossier::{Dossier, source as report};
pub(crate) use package::{Order as Wanted, package};
pub(crate) use parts::{item, owed, parts};
pub(crate) use place::{Order, alone, cropped, into};
pub(crate) use set::set;
pub use sim::{SimError, mjcf_xml, urdf_xml, xml_escape};
pub use sim_pack::{
    JointSpec, SimPack, SrdfGroup, box_inertia, build_sim_pack, build_sim_pack_from_chain,
    joint_spec_to_kind, srdf_xml,
};
pub use twin::{
    TwinError, TwinPart, ifc_guid, ifc4_spf, usda_scene, verify_ifc4_spf, verify_usda_scene,
};
pub(crate) use write::ended;
pub(crate) use write::{Export, Writes, along, asked};
use write::{Solved, beside, write, write_zoom};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Form {
    Dxf,
    Dwg,
    Svg,
    Pdf,
    Png,
    Step,
    Stl,
    #[value(name = "3mf")]
    Threemf,
    #[value(name = "gcode", alias = "nc")]
    Gcode,
    Glb,
    Gltf,
    Urdf,
    Mjcf,
    Typ,
}

impl Form {
    pub(crate) const fn ending(self) -> &'static str {
        match self {
            Self::Dxf => "dxf",
            Self::Dwg => "dwg",
            Self::Svg => "svg",
            Self::Pdf => "pdf",
            Self::Png => "png",
            Self::Step => "step",
            Self::Stl => "stl",
            Self::Threemf => "3mf",
            Self::Gcode => "gcode",
            Self::Glb => "glb",
            Self::Gltf => "gltf",
            Self::Urdf => "urdf",
            Self::Mjcf => "mjcf",
            Self::Typ => "typ",
        }
    }

    const fn solid(self) -> bool {
        matches!(
            self,
            Self::Step
                | Self::Stl
                | Self::Threemf
                | Self::Gcode
                | Self::Glb
                | Self::Gltf
                | Self::Urdf
                | Self::Mjcf
        )
    }
}

fn encode_many<F>(to: &[Form], encode: F) -> Result<Vec<Vec<u8>>, String>
where
    F: Fn(Form) -> Result<Vec<u8>, String> + Sync,
{
    crate::pool::try_map_lpt(to, |_| 1, |form| encode(*form))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StepMode {
    Plain,
    Ap242Pmi,
}

fn model(
    design: &Design,
    bodies: &[Body],
    to: &[Form],
    step_mode: StepMode,
) -> Result<Made, String> {
    let forms = forms(design, bodies).map_err(|fault| {
        format!(
            "{}: {}\n    fix: {}\n",
            fault.path, fault.message, fault.fix
        )
    })?;
    let skins = forms
        .skins(bodies)
        .map_err(|err| format!("{err}\n    fix: run `arc verify` and look at this piece\n"))?;
    let notes = forms.crossed(bodies);
    let solids = std::sync::OnceLock::new();
    let files = encode_many(to, |form| match form {
        Form::Stl => Ok(stl(&skins)),
        Form::Threemf => threemf(&skins).map_err(|err| format!("{err}\n")),
        Form::Gcode => arc_cam::program(design)
            .map(String::into_bytes)
            .map_err(|err| {
                format!(
                    "{err}
"
                )
            }),
        Form::Glb => Ok(glb(&skins)),
        Form::Gltf => Ok(gltf(&skins)),
        Form::Urdf => sim::urdf_of(design, bodies, &skins),
        Form::Mjcf => sim::mjcf_of(design, bodies, &skins),
        _ => {
            let solids = solids.get_or_init(|| {
                let solids = skins.iter().map(|(path, skin)| (path.clone(), brep(skin)));
                solids.collect::<Vec<_>>()
            });
            let written = match step_mode {
                StepMode::Ap242Pmi => {
                    let model = crate::tune::diff::pmi::extract_pmi(design);
                    step_ap242(&design.root.name, solids, &model)
                }
                StepMode::Plain => step(&design.root.name, solids),
            };
            written
                .map_err(|err| format!("{err}\n    fix: run `arc verify` and look at this piece\n"))
        }
    })?;
    let notes = notes
        .iter()
        .map(|crossed| format!("{}\n    fix: {}", crossed.say(), Crossed::FIX));
    Ok((files, notes.collect()))
}

type Made = (Vec<Vec<u8>>, Vec<String>);

#[derive(Debug)]
pub struct Drawn {
    pub bytes: Vec<u8>,
    pub sheet: Sheet,
    pub notes: Vec<Note>,
}

fn encoded(sheet: &Sheet, to: Form) -> Result<Vec<u8>, String> {
    Ok(match to {
        Form::Dxf => dxf(sheet)?,
        Form::Dwg => dwg(sheet)?,
        Form::Pdf => pdf(sheet)?,
        Form::Png => png(sheet)?,
        _ => svg(sheet).into_bytes(),
    })
}

pub(crate) fn picture(
    file: &str,
    to: &[Form],
    view: Option<&str>,
    out: Option<String>,
    zoom: Option<&str>,
) -> Outcome {
    if to
        .iter()
        .any(|to| !matches!(to, Form::Svg | Form::Png | Form::Pdf))
    {
        return Err("a drawing is shown as svg, png or pdf\n    fix: add `--to png`\n".to_owned());
    }
    let stem = Path::new(file).with_extension("");
    let stem = stem.to_string_lossy();
    let name = view.map_or(String::new(), |view| format!(".{view}"));
    let many = to.len() > 1;
    let at = |to: Form| {
        let usual = format!("{stem}{name}.{}", to.ending());
        match &out {
            Some(given) if many => beside(given, to.ending(), &usual),
            Some(given) => ended(given, to.ending()),
            None => usual,
        }
    };
    let plotted = arc_drawing::plot(Path::new(file), view)?;
    let (files, zoom_bytes, said) = match plotted {
        Some(plotted) => {
            let all = if view.is_none() && to.contains(&Form::Pdf) && !plotted.others.is_empty() {
                arc_drawing::plots(Path::new(file))?
            } else {
                Vec::new()
            };
            let files = encode_many(to, |form| {
                Ok(match form {
                    Form::Pdf if all.len() > 1 => {
                        pdf_plots(&all.iter().map(|own| &own.plot).collect::<Vec<_>>())?
                    }
                    Form::Pdf => pdf_plot(&plotted.plot)?,
                    Form::Png => png_plot(&plotted.plot)?,
                    _ => svg_plot(&plotted.plot)?.into_bytes(),
                })
            })?;
            let zoomed = zoom
                .map(|_| zoom_plot_png(&plotted.plot, &[]))
                .transpose()?;
            let said = if all.len() > 1 && to == [Form::Pdf] {
                pages(&all)
            } else {
                told(&plotted)
            };
            (files, zoomed, said)
        }
        None => {
            let sheet = lift::page(file)?.picture(view)?;
            let files = encode_many(to, |form| encoded(&sheet, form))?;
            let zoomed = zoom.map(|_| zoom_png(&sheet)).transpose()?;
            (
                files,
                zoomed,
                "a close-up with rulers, not the sheet\n".to_owned(),
            )
        }
    };
    let (head, rest) = said.split_once('\n').unwrap_or((said.as_str(), ""));
    let mut text = String::new();
    for (form, bytes) in to.iter().zip(&files) {
        let out = at(*form);
        keep(&out, bytes).map_err(|err| format!("{out} cannot be written: {err}\n"))?;
        text.line(format_args!("{out}  {head}"));
    }
    if let (Some(zoom_out), Some(bytes)) = (zoom, zoom_bytes) {
        keep(zoom_out, &bytes).map_err(|err| format!("{zoom_out} cannot be written: {err}\n"))?;
        text.line(format_args!("{zoom_out}  zoom 2x3"));
    }
    text.push_str(rest);
    Ok((text, true))
}

#[derive(Clone, Debug)]
pub struct SheetPng {
    pub png: Vec<u8>,
    pub name: String,
    pub size: String,
    pub paper: [f64; 2],
    pub others: Vec<String>,
}

pub fn sheet_png(file: &Path, view: Option<&str>, crop: Option<&Crop>) -> Result<SheetPng, String> {
    let Some(plotted) = arc_drawing::plot(file, view)? else {
        let name = view.unwrap_or_default();
        return Err(format!(
            "the drawing has no sheet named {name}\n    fix: leave the sheet name out to print the first one\n"
        ));
    };
    let png = match crop {
        Some(crop) => {
            if crop.low.x >= plotted.plot.width
                || crop.low.y >= plotted.plot.height
                || crop.high.x <= 0.0
                || crop.high.y <= 0.0
            {
                return Err(format!(
                    "crop lies outside the {:.0} x {:.0} mm sheet\n    fix: choose X in 0..{:.0} and Y in 0..{:.0}\n",
                    plotted.plot.width,
                    plotted.plot.height,
                    plotted.plot.width,
                    plotted.plot.height
                ));
            }
            png_crop(&plotted.plot, crop)?
        }
        None => png_plot(&plotted.plot)?,
    };
    Ok(SheetPng {
        png,
        paper: [plotted.plot.width, plotted.plot.height],
        name: plotted.name,
        size: plotted.size,
        others: plotted.others,
    })
}

pub fn sheet_svg(file: &Path, view: Option<&str>) -> Result<String, String> {
    let Some(plotted) = arc_drawing::plot(file, view)? else {
        let name = view.unwrap_or_default();
        return Err(format!(
            "the drawing has no sheet named {name}\n    fix: leave the sheet name out to print the first one\n"
        ));
    };
    svg_plot_colored(&plotted.plot, &[])
}

#[derive(Debug)]
pub struct SheetScene {
    pub scene: Vec<u8>,
    pub snapshot: Vec<u8>,
    pub name: String,
    pub items: usize,
}

const SCENE_BROTLI: i32 = 5;
const SCENE_WINDOW: i32 = 22;
const SNAPSHOT_ZSTD: i32 = 3;

pub fn sheet_scene(file: &Path, view: Option<&str>) -> Result<SheetScene, String> {
    let Some(sheet) = arc_drawing::scene(file, view)? else {
        let name = view.unwrap_or_default();
        return Err(format!(
            "the drawing has no sheet named {name}\n    fix: leave the sheet name out to open the first one\n"
        ));
    };
    let json =
        serde_json::to_vec(&sheet).map_err(|err| format!("the scene did not write: {err}\n"))?;
    let mut scene = Vec::with_capacity(json.len() / 4);
    let params = brotli::enc::BrotliEncoderParams {
        quality: SCENE_BROTLI,
        lgwin: SCENE_WINDOW,
        ..brotli::enc::BrotliEncoderParams::default()
    };
    brotli::BrotliCompress(&mut json.as_slice(), &mut scene, &params)
        .map_err(|err| format!("the scene did not pack: {err}\n"))?;
    let snapshot =
        arc_geom::sheet::to_snapshot(&sheet, |raw| zstd::bulk::compress(raw, SNAPSHOT_ZSTD))
            .map_err(|err| format!("{err}\n"))?;
    Ok(SheetScene {
        scene,
        snapshot,
        items: sheet.entities().count(),
        name: sheet.layout,
    })
}

fn pages(all: &[arc_drawing::Plotted]) -> String {
    let named = all.iter().map(|own| format!("{} ({})", own.name, own.size));
    let mut text = format!(
        "{} sheets: {}\n",
        all.len(),
        named.collect::<Vec<_>>().join(", ")
    );
    for own in all {
        for note in &own.notes {
            text.line(format_args!("note: {}: {note}", own.name));
        }
    }
    text
}

fn told(plotted: &arc_drawing::Plotted) -> String {
    let mut text = format!("sheet {}, {}\n", plotted.name, plotted.size);
    for note in &plotted.notes {
        text.line(format_args!("note: {note}"));
    }
    if !plotted.others.is_empty() {
        text.line(format_args!(
            "note: other sheets in the file: {}; plot one with `--view NAME`",
            plotted.others.join(", ")
        ));
    }
    text
}

pub(crate) fn draw(
    (design, bodies): (&Design, &[Body]),
    to: Form,
    source: Option<String>,
    inputs: Inputs<'_>,
) -> Result<Drawn, String> {
    if to == Form::Typ {
        return Err("a report is a text, not a drawing\n    fix: run `arc render FILE --to typ` without --view, --parts or --drawing\n".to_owned());
    }
    if to.solid() {
        return Err("a solid file is written by `render`, not drawn on a sheet\n".to_owned());
    }
    has_shape(design, bodies)?;
    let (mut sheet, notes) = compose(design, bodies, inputs);
    sheet.source = source;
    let bytes = encoded(&sheet, to)?;
    Ok(Drawn {
        bytes,
        sheet,
        notes,
    })
}

fn has_shape(design: &Design, bodies: &[Body]) -> Result<(), String> {
    if bodies.is_empty() {
        return Err(format!(
            "`{}` has no shape\n    fix: add a solid such as cylinder {{ d = 20 mm, length = 50 mm }}\n",
            design.root.name
        ));
    }
    Ok(())
}

fn laid(
    (design, bodies): (&Design, &[Body]),
    source: Option<String>,
) -> Result<(Sheet, Vec<Note>), String> {
    has_shape(design, bodies)?;
    let (mut sheet, notes) = store::compose(design, bodies).as_ref().clone();
    sheet.source = source;
    Ok((sheet, notes))
}

pub(crate) fn ensure_parent(out: &str) -> std::io::Result<()> {
    if let Some(parent) = Path::new(out)
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

pub(crate) fn keep(out: &str, bytes: &[u8]) -> std::io::Result<()> {
    ensure_parent(out)?;
    arc_syntax::keep(out, bytes)
}

pub(crate) fn same(file: &str, part: Option<&str>, sheet: &str, params: Option<&str>) -> Outcome {
    let end = Path::new(sheet)
        .extension()
        .map_or_else(String::new, |end| end.to_string_lossy().into_owned());
    let form = Form::from_str(&end, true).map_err(|err| {
        format!("{sheet} is not a drawing: {err}\n    fix: give a dxf, dwg, svg, pdf or png file\n")
    })?;
    let kept = std::fs::read(sheet).map_err(|err| format!("{sheet} cannot be read: {err}\n"))?;
    let (design, bodies) = find::sheet_with(file, part, params)?;
    let drawn = draw((&design, &bodies), form, source::of(&kept), &|| {
        find::moves(&design)
    })?;
    let same = drawn.bytes == kept;
    let mut text = if same {
        format!("{sheet} is what {file} draws\n")
    } else {
        format!(
            "{sheet} is not what {file} draws: one of them changed since\n    fix: run `arc render {file} --to {end} --out {sheet}`, which replaces edits made by hand\n"
        )
    };
    let faults = drawn.sheet.told.iter().filter(|one| one.kind == "fault");
    let faults: Vec<&str> = faults.filter_map(|one| one.say()).collect();
    for fault in &faults {
        text.line(format_args!("fault: {fault}"));
    }
    Ok((text, same && faults.is_empty()))
}

fn shaped(node: &Node) -> bool {
    !node.pieces.is_empty() || node.nodes.iter().any(shaped)
}

fn folder(root: &str, export: Export<'_>, out: Option<&str>) -> Outcome {
    let base = Path::new(root);
    let project = LoadedProject::load(base, &[], &FsStore).map_err(|err| err.shown())?;
    let record = project.record();
    let rule_sources = project.rule_sources();
    let mut found = record.judge(&rule_sources);
    found.problems.extend(project.lock_problems());
    let mut text = String::new();
    let mut whole = true;
    for (name, design) in &found.designs {
        let export = if shaped(&design.root) {
            export
        } else if export.dossiers.is_empty() {
            continue;
        } else {
            export.reports()
        };
        let file = base.join(name).to_string_lossy().into_owned();
        let spot = out.map(|out| Path::new(out).join(Path::new(name).parent().unwrap_or(base)));
        if let Some(spot) = &spot {
            std::fs::create_dir_all(spot)
                .map_err(|err| format!("{} cannot be made: {err}\n", spot.display()))?;
        }
        let spot = spot.map(|spot| spot.to_string_lossy().into_owned());
        let (told, ok) = render(&file, export, None, None, spot)?;
        whole &= ok;
        text.push_str(&told);
    }
    if text.is_empty() {
        return Err(format!(
            "{root} has no design that can be drawn\n    fix: run `arc verify {root}`\n"
        ));
    }
    let drawn = !found.problems.iter().any(|one| one.cause == Cause::Text);
    if !found.pass() {
        text.line(format_args!(
            "warning: {} problems; run `arc verify {root}`",
            found.problems.len()
        ));
    }
    Ok((text, drawn && whole))
}

pub(crate) fn render(
    file: &str,
    export: Export<'_>,
    part: Option<&str>,
    params: Option<&str>,
    out: Option<String>,
) -> Outcome {
    render_zoom(file, export, part, params, out, None)
}

pub(crate) fn render_zoom(
    file: &str,
    export: Export<'_>,
    part: Option<&str>,
    params: Option<&str>,
    out: Option<String>,
    zoom: Option<&str>,
) -> Outcome {
    if Path::new(file).is_dir() {
        if zoom.is_some() {
            return Err("--zoom needs one .arcl file, not a folder\n".to_owned());
        }
        if part.is_some() {
            return Err("--part needs one .arcl file, not a folder\n".to_owned());
        }
        if params.is_some() {
            return Err("--params needs one .arcl file, not a folder\n".to_owned());
        }
        return folder(file, export, out.as_deref());
    }
    let (design, bodies) = find::sheet_with(file, part, params)?;
    let solved = Solved {
        design: &design,
        bodies: &bodies,
        report: &design,
    };
    let text = write_zoom(file, export, solved, part, out, zoom)?;
    let ok = complete(&text);
    Ok((text, ok))
}

pub(crate) fn complete(text: &str) -> bool {
    !text.lines().any(|line| line.starts_with(arc_cad::ERROR))
}

pub(crate) fn faults(design: &Design) -> Vec<arc_design::Fault> {
    let lost = pull::lost(design).into_iter();
    let fault = |problem: crate::folder::record::Problem| arc_design::Fault {
        path: problem.at,
        message: problem.message,
        fix: problem.fix,
    };
    lost.map(fault).collect()
}

#[cfg(test)]
#[path = "render.test.rs"]
mod tests;
