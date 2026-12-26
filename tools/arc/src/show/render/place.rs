use std::path::Path;

use arc_cad::{Crop, P2, lone, png_sheet_crop};
use arc_drawing::{Piece, put};
use arc_syntax::Lines as _;

use super::Form;
use super::encoded;
use super::ended;
use super::keep;
use super::sheet_png;
use crate::Outcome;
use crate::folder::find;
use crate::lift;

const CROP_WIDE: u32 = 2000;

fn parse_crop(spec: &str) -> Result<Crop, String> {
    let wrong = || {
        format!(
            "`{spec}` is not a crop box\n    fix: write --crop X,Y,W,H in sheet mm (e.g. --crop 200,0,180,90)\n"
        )
    };
    let nums: Vec<f64> = spec
        .split(',')
        .map(|s| s.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(wrong)?;
    let [x, y, w, h] = nums.as_slice() else {
        return Err(wrong());
    };
    if !(*w > 0.0 && *h > 0.0) {
        return Err(wrong());
    }
    Ok(Crop {
        low: P2::new(*x, *y),
        high: P2::new(*x + *w, *y + *h),
        wide: CROP_WIDE,
    })
}

pub(crate) fn cropped(
    file: &str,
    part: Option<&str>,
    params: Option<&str>,
    view: Option<&str>,
    spec: &str,
    out: Option<String>,
) -> Outcome {
    if Path::new(file).is_dir() {
        return Err("--crop needs one file, not a folder\n".to_owned());
    }
    let crop = parse_crop(spec)?;
    let stem = Path::new(file).with_extension("");
    let file_stem = stem
        .file_name()
        .map_or_else(|| "sheet".to_owned(), |s| s.to_string_lossy().into_owned());
    let suffix = part.map_or(String::new(), |p| format!(".{p}"));
    let dest = match out {
        Some(given) if Path::new(&given).is_dir() => Path::new(&given)
            .join(format!("{file_stem}{suffix}.crop.png"))
            .to_string_lossy()
            .into_owned(),
        Some(given) => ended(&given, "png"),
        None => format!("{}{suffix}.crop.png", stem.to_string_lossy()),
    };
    let (bytes, label) = if lift::drawn(file) {
        let shot = sheet_png(Path::new(file), view, Some(&crop))?;
        let head = if shot.name.is_empty() {
            format!("crop ({spec})")
        } else {
            format!("{} crop ({spec})", shot.name)
        };
        (shot.png, head)
    } else {
        let (design, bodies) = find::sheet_with(file, part, params)?;
        let (sheet, _) = match view {
            Some(name) => lone(&design, &bodies, name, None)?,
            None => crate::folder::cache::laid::compose(&design, &bodies)
                .as_ref()
                .clone(),
        };
        let bytes = png_sheet_crop(&sheet, &crop)?;
        let head = if sheet.name.is_empty() {
            format!("crop ({spec})")
        } else {
            format!("{} crop ({spec})", sheet.name)
        };
        (bytes, head)
    };
    keep(&dest, &bytes).map_err(|err| format!("{dest} cannot be written: {err}\n"))?;
    Ok((format!("{dest}  {label}\n"), true))
}

pub(crate) struct Order<'a> {
    pub(crate) file: &'a str,
    pub(crate) part: Option<&'a str>,
    pub(crate) params: Option<&'a str>,
    pub(crate) view: &'a str,
    pub(crate) to: Option<Form>,
    pub(crate) out: Option<String>,
}

pub(crate) fn alone(order: Order<'_>) -> Outcome {
    let Order {
        file, part, params, ..
    } = order;
    let to = order.to.unwrap_or(Form::Dxf);
    if to.solid() || Path::new(file).is_dir() {
        return Err("--view draws one view of one .arcl file on a sheet\n    fix: use dxf, dwg, svg, pdf or png, or leave out --view\n".to_owned());
    }
    let (design, bodies) = find::sheet_with(file, part, params)?;
    let (mut sheet, notes) = lone(&design, &bodies, order.view, None)?;
    sheet.name.clear();
    let bytes = encoded(&sheet, to)?;
    let stem = file.trim_end_matches(".arcl");
    let part = part.map_or(String::new(), |part| format!(".{part}"));
    let out = order
        .out
        .unwrap_or_else(|| format!("{stem}{part}.{}.{}", order.view, to.ending()));
    keep(&out, &bytes).map_err(|err| format!("{out} cannot be written: {err}\n"))?;
    let mut text = format!("{out}  {} at scale {}\n", order.view, sheet.scale);
    for note in &notes {
        text.line(format_args!("note: {}", note.0));
    }
    Ok((text, true))
}

fn corner(text: &str) -> Result<P2, String> {
    let wrong = || format!("`{text}` is not a place\n    fix: write --at 120,45\n");
    let (x, y) = text.split_once(',').ok_or_else(wrong)?;
    let number = |text: &str| {
        let value = text.trim().parse::<f64>().ok();
        value.filter(|value| value.is_finite()).ok_or_else(wrong)
    };
    Ok(P2::new(number(x)?, number(y)?))
}

pub(crate) fn into(order: Order<'_>, sheet: &str, at: Option<&str>) -> Outcome {
    let end = Path::new(sheet).extension().unwrap_or_default();
    let end = end.to_string_lossy().to_lowercase();
    if !lift::drawn(sheet) {
        return Err(format!(
            "{sheet} is no drawing\n    fix: give --into a .dxf or .dwg file\n"
        ));
    }
    let out = order.out.unwrap_or_else(|| {
        let stem = Path::new(sheet).with_extension("");
        format!("{}.{}.{end}", stem.to_string_lossy(), order.view)
    });
    let kind = Path::new(&out).extension().unwrap_or_default();
    let other = order.to.filter(|to| to.ending() != end);
    if other.is_some() || !kind.eq_ignore_ascii_case(end.as_str()) {
        return Err(format!(
            "{sheet} stays a {end} file\n    fix: name the output .{end} and leave out --to\n"
        ));
    }
    let at = at.map(corner).transpose()?;
    let told = |err: arc_drawing::Stuck| {
        let err = err.to_string();
        format!("{}\n", err.trim_end())
    };
    let into = Path::new(sheet);
    let placed = if lift::drawn(order.file) {
        let page = lift::page(order.file)?;
        let piece = Piece::Sheet {
            page: &page,
            name: order.view,
        };
        put(into, &piece, at).map_err(told)?
    } else {
        let (design, bodies) = find::sheet_with(order.file, order.part, order.params)?;
        let piece = Piece::View {
            design: &design,
            bodies: &bodies,
            name: order.view,
        };
        put(into, &piece, at).map_err(told)?
    };
    keep(&out, &placed.bytes).map_err(|err| format!("{out} cannot be written: {err}\n"))?;
    let mut text = String::new();
    let mut said = placed.said.iter();
    if let Some(head) = said.next() {
        text.line(format_args!("{out}  {head}"));
    }
    for line in said {
        text.line(format_args!("note: {line}"));
    }
    Ok((text, true))
}

#[cfg(test)]
#[path = "place.test.rs"]
mod tests;
