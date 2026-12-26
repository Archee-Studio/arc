use arc_geom::sheet::Ask;
use arc_geom::{BBox, Point};

use crate::change::Drawing;

pub(crate) const SHEET: &str = "sheet";

pub(crate) fn asked(path: &str) -> bool {
    path.strip_prefix(SHEET)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['@', '.']))
}

fn wrong(path: &str) -> String {
    format!(
        "`{path}` names nothing on a sheet\n    fix: sheet, sheet@X,Y,R, sheet@X,Y,W,H, sheet.layer=NAME, sheet.part=NAME, sheet.block=NAME or sheet.handles=2A,2B\n"
    )
}

fn region(place: &str) -> Option<BBox> {
    let all: Option<Vec<f64>> = place
        .split(',')
        .map(|own| own.trim().parse().ok())
        .collect();
    match all?.as_slice() {
        [x, y, r] => Some(BBox {
            min: Point::new(x - r, y - r),
            max: Point::new(x + r, y + r),
        }),
        [x, y, w, h] => Some(BBox {
            min: Point::new(*x, *y),
            max: Point::new(x + w, y + h),
        }),
        _ => None,
    }
}

pub(crate) struct Look<'a> {
    file: &'a str,
    view: Option<&'a str>,
    most: Option<usize>,
    drawing: Option<Drawing>,
}

impl<'a> Look<'a> {
    pub(crate) const fn new(file: &'a str, view: Option<&'a str>, most: Option<usize>) -> Self {
        Self {
            file,
            view,
            most,
            drawing: None,
        }
    }

    pub(crate) fn told(&mut self, path: &str) -> Result<String, String> {
        let mut ask = Ask {
            most: self.most,
            ..Ask::default()
        };
        let rest = path.strip_prefix(SHEET).ok_or_else(|| wrong(path))?;
        let handles: Vec<&str>;
        if let Some(place) = rest.strip_prefix('@') {
            ask.region = Some(region(place).ok_or_else(|| wrong(path))?);
        } else if let Some(rest) = rest.strip_prefix('.') {
            match rest.split_once('=').ok_or_else(|| wrong(path))? {
                ("layer", name) => ask.layer = Some(name),
                ("part", name) => ask.part = Some(name),
                ("block", name) => ask.block = Some(name),
                ("handles", names) if !names.trim().is_empty() => {
                    handles = names.split(',').map(str::trim).collect();
                    ask.handles = &handles;
                }
                _ => return Err(wrong(path)),
            }
        }
        let drawing = match self.drawing.take() {
            Some(own) => own,
            None => Drawing::open(self.file, self.view)?,
        };
        self.drawing.insert(drawing).told(&ask)
    }
}
