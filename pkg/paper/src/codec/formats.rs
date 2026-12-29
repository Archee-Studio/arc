use std::fmt::Write as _;

use arc_machine::Machine;
use arc_sys::format::{Carries, File, Format, Found, Made, Work, unmarked};

use crate::codec::provenance::read_provenance_bytes;
use crate::codec::regions::extract_svg_zoom_regions;
use crate::codec::release::Release;
use crate::codec::{DrawingBackend, resolve_backend};
use crate::error::PaperError;
use crate::layout::zoom::{ZoomRequest, crop_svg_to_zoom, resolve_zoom_region};
use crate::{Drawing, drawn};

pub const FORMATS: [Format; 5] = [
    sheet("svg", &[], unmarked, write_svg, None, "layers a drawing program can edit"),
    sheet("pdf", &[], unmarked, write_pdf, None, "layers and part names"),
    sheet("png", &[], unmarked, write_png, None, "lines, layers and part names"),
    sheet("dxf", &["text", "binary", "r12"], is_dxf, write_dxf, Some(read_cad), "the solid"),
    sheet(
        "dwg",
        &["r2018", "r2013", "r2010", "r2007", "r2004", "r2000"],
        is_dwg,
        write_dwg,
        Some(read_cad),
        "the solid",
    ),
];

const MARGIN: f64 = 0.2;
const LEAST_MARGIN: f64 = 6.0;

const fn sheet(
    name: &'static str,
    settings: &'static [&'static str],
    known: fn(&[u8]) -> bool,
    write: arc_sys::format::Write,
    read: Option<arc_sys::format::Read>,
    without: &'static str,
) -> Format {
    Format {
        name,
        endings: &[],
        settings,
        carries: Carries::Sheet,
        without,
        known,
        write: Some(write),
        read,
    }
}

#[derive(Clone, Debug)]
pub struct FlatSheet {
    pub svg: String,
    pub notes: Vec<String>,
}

#[derive(Debug)]
pub struct Sheets {
    pub main: Drawing,
    pub pages: Vec<(String, Drawing)>,
}

impl Sheets {
    pub fn of(machine: &Machine) -> Result<Self, PaperError> {
        let model = drawn(machine.clone())?;
        let pages = model.pages()?;
        Ok(Self {
            pages: pages.into_iter().map(|(name, page)| (name, page.draw())).collect(),
            main: model.draw(),
        })
    }

    #[must_use]
    pub fn notes(&self) -> Vec<String> {
        let mut out = self.main.notes.clone();
        for (name, page) in &self.pages {
            out.extend(page.notes.iter().map(|note| format!("{name}: {note}")));
        }
        out
    }

    fn files(
        &self,
        work: &Work<'_>,
        ending: &str,
        write: impl Fn(&Drawing) -> Result<Vec<u8>, PaperError>,
    ) -> Result<Vec<File>, String> {
        let name = work.name;
        let first = std::iter::once((format!("{name}.{ending}"), &self.main));
        let rest = self.pages.iter().map(|(page, own)| (format!("{name}.{page}.{ending}"), own));
        first
            .chain(rest)
            .map(|(path, own)| Ok(File::new(path, write(own).map_err(|err| err.to_string())?)))
            .collect()
    }
}

pub fn sheets(work: &Work<'_>) -> Result<std::rc::Rc<Sheets>, String> {
    let shelf = work.shelf;
    shelf.make(|| Sheets::of(&*shelf.need::<Machine>()?).map_err(|err| err.to_string()))
}

fn write_svg(work: &Work<'_>) -> Result<Made, String> {
    let ending = "svg";
    let flat = work.shelf.find::<FlatSheet>();
    let mut made = match &flat {
        Some(flat) => {
            let file = File::new(format!("{}.{ending}", work.name), flat.svg.clone());
            Made::from(file)
        }
        None => Made {
            files: sheets(work)?.files(work, ending, |own| Ok(own.svg().into_bytes()))?,
            ..Made::default()
        },
    };
    let (Some(query), Some(first)) = (&work.wish.focus, made.files.first_mut()) else {
        return Ok(made);
    };
    let region = match flat {
        Some(_) => None,
        None => sheets(work)?.main.region(query),
    };
    let whole = String::from_utf8_lossy(&first.bytes).into_owned();
    let regions = region.map_or_else(|| extract_svg_zoom_regions(&whole), |own| vec![own]);
    let wish = ZoomRequest {
        query: query.clone(),
        margin_ratio: MARGIN,
        min_margin_mm: LEAST_MARGIN,
        output_width_px: work.wish.width_px,
    };
    let zoom = resolve_zoom_region(&regions, &wish).map_err(|err| err.to_string())?;
    let cropped = crop_svg_to_zoom(&whole, &zoom).map_err(|err| err.to_string())?;
    first.bytes = cropped.into_bytes();
    let (x, y, wide, high) = zoom.viewbox;
    made.notes.push(format!(
        "focused `{}` -> matched {:?}, viewBox=({x:.2}, {y:.2}, {wide:.2}, {high:.2})",
        zoom.query, zoom.matched_names
    ));
    made.focused = true;
    Ok(made)
}

fn write_pdf(work: &Work<'_>) -> Result<Made, String> {
    let sheets = sheets(work)?;
    let more: Vec<&Drawing> = sheets.pages.iter().map(|(_, page)| page).collect();
    let bytes = sheets.main.pdf_with(&more).map_err(|err| err.to_string())?;
    Ok(File::new(format!("{}.pdf", work.name), bytes).into())
}

fn write_png(work: &Work<'_>) -> Result<Made, String> {
    let files = sheets(work)?.files(work, "png", Drawing::png)?;
    Ok(Made {
        files,
        ..Made::default()
    })
}

fn write_dxf(work: &Work<'_>) -> Result<Made, String> {
    write_cad(work, "dxf")
}

fn write_dwg(work: &Work<'_>) -> Result<Made, String> {
    write_cad(work, "dwg")
}

fn write_cad(work: &Work<'_>, ending: &str) -> Result<Made, String> {
    let fault = |err: PaperError| err.to_string();
    let release = Release::of(ending, work.setting)
        .ok_or_else(|| format!("{ending} has no release `{}`", work.setting.unwrap_or("")))?;
    let engine = work.wish.engine.as_deref().map(DrawingBackend::parse);
    let engine = engine.transpose().map_err(fault)?.unwrap_or_default();
    let files = sheets(work)?.files(work, ending, |own| own.cad(release, engine))?;
    Ok(Made {
        files,
        notes: vec![format!("drawing_backend={}", resolve_backend(engine).as_str())],
        focused: false,
    })
}

fn is_dwg(bytes: &[u8]) -> bool {
    bytes.starts_with(b"AC10")
}

fn is_dxf(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(bytes.get(..200).unwrap_or(bytes)).into_owned();
    let mut lines = head.lines().map(str::trim);
    match (lines.next(), lines.next()) {
        (Some("AutoCAD Binary DXF"), _) | (Some("0"), Some("SECTION")) => true,
        (Some("999"), Some(_)) => true,
        _ => false,
    }
}

fn read_cad(bytes: &[u8]) -> Result<Found, String> {
    let seen = read_provenance_bytes(bytes).map_err(|err| err.to_string())?;
    let listed = |kinds: &std::collections::BTreeMap<String, usize>| {
        let each: Vec<String> = kinds.iter().map(|(kind, count)| format!("{kind} {count}")).collect();
        each.join(", ")
    };
    let mut summary = format!("units={}, entities={}", seen.units, seen.entity_count);
    let _w = write!(summary, ", layers={}, part pictures={}", seen.layers.len(), seen.parts.len());
    let part = |own: &crate::codec::PartPicture| {
        let ([left, low], [right, high]) = (own.low, own.high);
        format!(
            "{} #{}: {} line(s) ({}), from ({left:.3}, {low:.3}) to ({right:.3}, {high:.3})",
            own.part,
            own.view_index,
            own.entity_count,
            listed(&own.kinds)
        )
    };
    let layers = format!("layers: {}", listed(&seen.layers));
    Ok(Found {
        count: seen.entity_count,
        skipped: 0,
        summary,
        lines: std::iter::once(layers).chain(seen.parts.iter().map(part)).collect(),
    })
}
