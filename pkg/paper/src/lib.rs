pub mod codec;
mod error;
mod ink;
pub mod layout;
mod lower;
mod pages;
pub mod plain;
pub mod project;
mod root;
#[cfg(test)]
mod safety_tests;

use std::collections::BTreeMap;

use arc_compiler::air::{AirPacket, SolvedPhase};
use arc_kernel::mesh::{Broken, Skin, skin_of};
use arc_kernel::solid::Body;
use arc_kernel::units::Quantity as UnitQty;

pub use crate::codec::acadrust::AcadrustCodec;
pub use crate::codec::cadaver::CadaverCodec;
pub use crate::codec::{
    CadCodec, DRAWING_BACKEND_ENV, DrawingAudit, DrawingBackend, DrawingDiff, DrawingFormat,
    DrawingParity, resolve_backend, select_codec,
};
pub use crate::error::PaperError;
pub use crate::ink::paper::Sheet;
pub use crate::layout::lint_2d::{
    Lint2dFinding, Lint2dKind, Lint2dPolicy, Lint2dReport, Lint2dSeverity,
};
pub use crate::layout::native_2d::{LineInk, NativeSheet2D};
pub use crate::layout::{lint_2d, native_2d, zoom};
pub use crate::project::facts::Known;
pub use crate::project::parts::{BevelToothHint, GearToothHint, SolidPart};

pub(crate) use crate::codec::print::TALL;
use crate::layout::check::verdict::verdict;
use crate::layout::zoom::ZoomRegion;
pub(crate) use crate::layout::rules::standard::place;
pub(crate) use crate::layout::sheet::{compose, tallied};
use crate::lower::{Design, Node, SolvedOverlay, lower_evaluated};

const LIBRARY: [&str; 2] = ["std.paper.", "std.mcad.shape."];

fn beside(path: &str) -> bool {
    path.split_once('.')
        .is_some_and(|(_, names)| names.starts_with('{'))
}

#[must_use]
pub fn drawable(source: &str) -> bool {
    source
        .lines()
        .filter_map(|line| line.strip_prefix("use "))
        .map(str::trim_start)
        .any(|path| LIBRARY.iter().any(|home| path.starts_with(home)) || beside(path))
}

pub type Reader<'a> = &'a dyn Fn(&str) -> Option<String>;

#[derive(Debug)]
pub struct Drawing {
    sheet: Sheet,
    pub notes: Vec<String>,
}

#[derive(Debug)]
pub struct Model {
    design: Design,
    bodies: Vec<Body>,
    warned: Vec<String>,
}

fn warnings(design: &Design) -> Vec<String> {
    let text = |node: &Node| Some(node.fact("warning")?.text()?.to_owned());
    let mut said: Vec<String> = design.root.walk().filter_map(text).collect();
    said.retain(|text| !text.is_empty());
    said
}

fn overlay_from_solved_air(packet: &AirPacket<SolvedPhase>) -> Result<SolvedOverlay, PaperError> {
    let decoded = arc_compiler::solve::decode_solved_vals(packet)
        .map_err(|err| PaperError::Design(err.to_string()))?;
    let mut overlay = BTreeMap::new();
    for var in decoded.vars {
        let qty = UnitQty::new(var.value, var.dims, false)
            .map_err(|err| PaperError::Design(err.to_string()))?;
        let _ = overlay.insert(var.name, qty);
    }
    Ok(overlay)
}

pub fn model(path: &str, read: Reader<'_>) -> Result<Model, PaperError> {
    model_with_overlay(path, read, None)
}

pub fn model_with_solved_air(
    path: &str,
    read: Reader<'_>,
    solved: &AirPacket<SolvedPhase>,
) -> Result<Model, PaperError> {
    let overlay = overlay_from_solved_air(solved)?;
    model_with_overlay(path, read, Some(&overlay))
}

fn model_with_overlay(
    path: &str,
    read: Reader<'_>,
    overlay: Option<&SolvedOverlay>,
) -> Result<Model, PaperError> {
    let part = root::evaluate(path, read)?;
    let (mut design, bodies) = lower_evaluated(&part, overlay)?;
    project::view::planes::settle(&mut design.root, &bodies).map_err(PaperError::Design)?;
    let warned = warnings(&design);
    if bodies.is_empty() {
        return Err(PaperError::Empty(path.to_owned()));
    }
    Ok(Model {
        design,
        bodies,
        warned,
    })
}

impl Model {
    #[must_use]
    pub fn facts(&self) -> Vec<(String, Known)> {
        project::facts::all(&self.design.root)
    }

    #[must_use]
    pub fn poses(&self) -> Vec<(String, Vec<[f64; 9]>)> {
        project::facts::poses(&self.design.root)
    }

    pub fn skins(&self) -> Result<Vec<(String, Skin)>, PaperError> {
        let made = self
            .bodies
            .iter()
            .map(|body| Ok((body.path.clone(), skin_of(body)?)));
        made.collect::<Result<_, Broken>>()
            .map_err(|err| PaperError::Write(format!("{err:?}")))
    }

    pub fn solid_parts(&self) -> Result<Vec<SolidPart>, PaperError> {
        project::parts::solid_parts(&self.design.root, &self.bodies)
    }

    #[must_use]
    pub fn shared(&self) -> Vec<Vec<String>> {
        let pairs = self.design.overlaps.iter();
        let pairs = pairs.map(|(a, b)| vec![a.clone(), b.clone()]);
        self.design.shared.iter().cloned().chain(pairs).collect()
    }

    #[must_use]
    pub fn warnings(&self) -> &[String] {
        &self.warned
    }

    pub fn pages(&self) -> Result<Vec<(String, Self)>, PaperError> {
        pages::pages(self)
    }

    #[must_use]
    pub fn draw(mut self) -> Drawing {
        project::mass::fill(&mut self.design, &self.bodies);
        let (sheet, notes) = compose(&self.design, &self.bodies, &Vec::new);
        let clash = self
            .design
            .overlaps
            .iter()
            .map(|(a, b)| format!("{a} and {b} take the same space"));
        Drawing {
            sheet,
            notes: self
                .warned
                .iter()
                .map(|text| format!("warning: {text}"))
                .chain(notes.into_iter().map(|note| note.0))
                .chain(clash)
                .collect(),
        }
    }
}

impl Drawing {
    pub fn dxf(&self) -> Result<Vec<u8>, PaperError> {
        AcadrustCodec::new().encode(&self.sheet, DrawingFormat::Dxf)
    }

    pub fn dxf_with_engine(&self, backend: DrawingBackend) -> Result<Vec<u8>, PaperError> {
        select_codec(backend)?.encode(&self.sheet, DrawingFormat::Dxf)
    }

    pub fn dwg(&self, format: DrawingFormat) -> Result<Vec<u8>, PaperError> {
        self.dwg_with_engine(format, DrawingBackend::Auto)
    }

    pub fn dwg_with_engine(
        &self,
        format: DrawingFormat,
        backend: DrawingBackend,
    ) -> Result<Vec<u8>, PaperError> {
        select_codec(backend)?.encode(&self.sheet, format)
    }

    #[must_use]
    pub fn lint_2d(&self, policy: &Lint2dPolicy) -> Lint2dReport {
        lint_2d::audit_sheet_2d(&self.sheet, policy)
    }

    #[must_use]
    pub fn faults(&self) -> Vec<String> {
        let lint = self.lint_2d(&Lint2dPolicy {
            check_leader_crossings: false,
            ..Lint2dPolicy::default()
        });
        let found = lint.findings.into_iter().map(|finding| finding.message);
        verdict(&self.sheet).into_iter().chain(found).collect()
    }

    #[must_use]
    pub fn region(&self, query: &str) -> Option<ZoomRegion> {
        zoom::part_region(&self.sheet, query)
    }

    pub fn pdf(&self) -> Result<Vec<u8>, PaperError> {
        self.pdf_with(&[])
    }

    pub fn pdf_with(&self, more: &[&Self]) -> Result<Vec<u8>, PaperError> {
        let sheets: Vec<&Sheet> = std::iter::once(self)
            .chain(more.iter().copied())
            .map(|drawing| &drawing.sheet)
            .collect();
        codec::print::pdf(&sheets).map_err(PaperError::Write)
    }

    pub fn png(&self) -> Result<Vec<u8>, PaperError> {
        AcadrustCodec::new().encode_png(&self.sheet)
    }

    #[must_use]
    pub fn svg(&self) -> String {
        AcadrustCodec::new().encode_svg(&self.sheet)
    }
}
