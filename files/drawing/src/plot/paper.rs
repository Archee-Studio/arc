mod close;
mod leaves;
mod opening;

use std::path::Path;

use acadrust::CadDocument;
use acadrust::entities::{EntityType, Viewport};
use acadrust::objects::{Layout, ObjectType};
use acadrust::types::{Handle, Matrix3, Matrix4, Transform, Vector3};
use arc_cad::{Mark, P2, Plot};

use super::shape::Pen;
use super::way::{Ends, TINY, Way, straight};
use super::{Hidden, Painter, area};
use crate::ink;
use crate::ring::Area;

pub use close::{CloseUp, close_up};
pub(crate) use leaves::{Leaf, leaves, piled};
pub(super) use opening::views;
pub use opening::{Opening, Space, space};

const ISO: [(&str, f64, f64); 6] = [
    ("A4", 297.0, 210.0),
    ("A3", 420.0, 297.0),
    ("A2", 594.0, 420.0),
    ("A1", 841.0, 594.0),
    ("A0", 1189.0, 841.0),
    ("2A0", 1682.0, 1189.0),
];
pub(super) const MODEL: &str = "Model";
const EDGE: f64 = 10.0;
const LAYOUT_PLOT: i16 = 5;
const STANDARD: [(i16, f64); 33] = [
    (1, 1536.0),
    (2, 768.0),
    (3, 384.0),
    (4, 192.0),
    (5, 128.0),
    (6, 96.0),
    (7, 64.0),
    (8, 48.0),
    (9, 32.0),
    (10, 24.0),
    (11, 16.0),
    (12, 12.0),
    (13, 4.0),
    (14, 2.0),
    (15, 1.0),
    (16, 1.0),
    (17, 2.0),
    (18, 4.0),
    (19, 8.0),
    (20, 10.0),
    (21, 16.0),
    (22, 20.0),
    (23, 30.0),
    (24, 40.0),
    (25, 50.0),
    (26, 100.0),
    (27, 0.5),
    (28, 0.25),
    (29, 0.125),
    (30, 0.1),
    (31, 0.01),
    (32, 0.001),
    (33, 8.0),
];

fn standard(kind: i16) -> Option<f64> {
    STANDARD
        .iter()
        .find(|(own, _)| *own == kind)
        .map(|(_, under)| 1.0 / under)
}

#[derive(Debug)]
pub struct Plotted {
    pub plot: Plot,
    pub name: String,
    pub size: String,
    pub others: Vec<String>,
    pub notes: Vec<String>,
}

pub(super) struct Page {
    pub(super) name: String,
    pub(super) handles: Vec<Handle>,
    pub(super) layout: Option<Layout>,
}

#[derive(Clone, Copy)]
struct Place {
    wide: f64,
    high: f64,
    scale: f64,
    by: P2,
}

impl Place {
    fn go(&self) -> Transform {
        Transform::from_scale(self.scale).then(&Transform::from_translation(Vector3::new(
            self.by.x, self.by.y, 0.0,
        )))
    }
}

fn sheet_port(port: &Viewport) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6 * (1.0 + a.abs());
    port.id == 1
        || (near(port.center.x, port.view_center.x)
            && near(port.center.y, port.view_center.y)
            && near(port.height, port.view_height)
            && port.view_target.x.hypot(port.view_target.y) < TINY)
}

pub(super) fn ports<'d>(doc: &'d CadDocument, page: &Page) -> Vec<&'d Viewport> {
    let found: Vec<&Viewport> = page
        .handles
        .iter()
        .filter_map(|handle| match doc.get_entity(*handle) {
            Some(EntityType::Viewport(port)) => Some(&**port),
            _ => None,
        })
        .collect();
    let lone = found.len() == 1;
    let mut first = true;
    found
        .into_iter()
        .filter(|port| {
            let sheet = std::mem::take(&mut first) && sheet_port(port) || port.id == 1;
            let window = !sheet || (lone && port.status.locked);
            let off = port.status.is_off || port.dxf_status == Some(0);
            window && !off && port.width > TINY && port.height > TINY
        })
        .collect()
}

pub(super) fn pages(doc: &CadDocument) -> Vec<Page> {
    let mut layouts: Vec<&Layout> = doc
        .objects
        .values()
        .filter_map(|object| match object {
            ObjectType::Layout(layout) => Some(layout),
            _ => None,
        })
        .collect();
    layouts.sort_by_key(|layout| (layout.tab_order, layout.handle.value()));
    let mut out = Vec::new();
    let mut model = Page {
        name: MODEL.to_owned(),
        handles: Vec::new(),
        layout: None,
    };
    for block in doc.block_records.iter() {
        if block.is_model_space() {
            model.handles.clone_from(&block.entity_handles);
        }
    }
    for layout in layouts {
        if layout.name.eq_ignore_ascii_case(MODEL) {
            model.layout = Some(layout.clone());
            continue;
        }
        let block = doc.block_records.iter().find(|block| {
            block.handle == layout.block_record
                || (!layout.handle.is_null() && block.layout == layout.handle)
        });
        if let Some(block) = block {
            out.push(Page {
                name: layout.name.clone(),
                handles: block.entity_handles.clone(),
                layout: Some(layout.clone()),
            });
        }
    }
    out.push(model);
    out
}

pub(super) fn pick(
    doc: &CadDocument,
    pages: &[Page],
    about: Option<&str>,
) -> Result<Option<usize>, String> {
    let index = match about {
        Some(about) => pages
            .iter()
            .position(|page| page.name.eq_ignore_ascii_case(about)),
        None => fullest(doc, pages),
    };
    match index {
        Some(index) => Ok(Some(index)),
        None if about.is_some() => Ok(None),
        None => {
            Err("the drawing is empty\n    fix: give a drawing with something in it\n".to_owned())
        }
    }
}

fn worked(doc: &CadDocument, pages: &[Page]) -> bool {
    let mut model = pages.iter().filter(|page| page.name == MODEL);
    model.any(|page| filled(doc, page))
}

fn printed<'p>(doc: &CadDocument, pages: &'p [Page]) -> Vec<&'p Page> {
    let worked = worked(doc, pages);
    let own = pages
        .iter()
        .filter(|page| page.name != MODEL && filled(doc, page));
    own.filter(|page| !worked || !ports(doc, page).is_empty())
        .collect()
}

fn fullest(doc: &CadDocument, pages: &[Page]) -> Option<usize> {
    let model = pages.iter().position(|page| page.name == MODEL);
    let worked = worked(doc, pages);
    let sheets = pages.iter().enumerate().filter(|(_, page)| {
        page.name != MODEL && filled(doc, page) && (!worked || !ports(doc, page).is_empty())
    });
    let best = sheets.fold(None::<(usize, usize)>, |best, (index, page)| match best {
        Some((_, most)) if most >= page.handles.len() => best,
        _ => Some((index, page.handles.len())),
    });
    best.map(|(index, _)| index)
        .or_else(|| model.filter(|_| worked))
        .or_else(|| pages.iter().position(|page| filled(doc, page)))
}

pub(super) fn filled(doc: &CadDocument, page: &Page) -> bool {
    let drawn = page.handles.iter().any(|handle| {
        doc.get_entity(*handle)
            .is_some_and(|entity| !matches!(entity, EntityType::Viewport(_)))
    });
    drawn || (page.name != MODEL && !ports(doc, page).is_empty())
}

fn named(wide: f64, high: f64) -> String {
    let near = |a: f64, b: f64| (a - b).abs() < 2.5;
    let iso = ISO.iter().find(|(_, long, short)| {
        (near(wide, *long) && near(high, *short)) || (near(wide, *short) && near(high, *long))
    });
    let size = format!("{wide:.0} x {high:.0} mm");
    iso.map_or_else(|| size.clone(), |(name, ..)| format!("{name}, {size}"))
}

fn fitted(drawn: Area, unit: f64) -> Place {
    let (wide, high) = (drawn.wide() * unit, drawn.high() * unit);
    let sheets = ISO
        .iter()
        .flat_map(|(_, long, short)| [(*long, *short), (*short, *long)]);
    for scale in [
        1.0, 2.0, 2.5, 4.0, 5.0, 10.0, 20.0, 50.0, 100.0, 0.5, 0.2, 0.1,
    ] {
        for (long, short) in sheets.clone() {
            let near = |a: f64, b: f64| (a / scale - b).abs() < 0.015 * b;
            if near(wide, long) && near(high, short) {
                let by = unit / scale;
                return Place {
                    wide: long,
                    high: short,
                    scale: by,
                    by: middle(drawn, by, (long, short)),
                };
            }
        }
    }
    let (long, short) = if wide >= high {
        (420.0, 297.0)
    } else {
        (297.0, 420.0)
    };
    let by = ((long - 2.0 * EDGE) / wide.max(TINY)).min((short - 2.0 * EDGE) / high.max(TINY));
    Place {
        wide: long,
        high: short,
        scale: by * unit,
        by: middle(drawn, by * unit, (long, short)),
    }
}

fn middle(drawn: Area, scale: f64, (wide, high): (f64, f64)) -> P2 {
    P2::new(
        (drawn.low.x + drawn.high.x).mul_add(-scale / 2.0, wide / 2.0),
        (drawn.low.y + drawn.high.y).mul_add(-scale / 2.0, high / 2.0),
    )
}

fn place(layout: &Layout, drawn: Area) -> Option<Place> {
    let (mut wide, mut high) = (layout.paper_width, layout.paper_height);
    if wide < 10.0 || high < 10.0 {
        return None;
    }
    let edges = [
        layout.plot_margin_left,
        layout.plot_margin_bottom,
        layout.plot_margin_right,
        layout.plot_margin_top,
    ];
    let [left, bottom, right, top] = edges;
    let (left, bottom, right, top) = match layout.plot_rotation {
        1 => (bottom, right, top, left),
        2 => (right, top, left, bottom),
        3 => (top, left, bottom, right),
        _ => (left, bottom, right, top),
    };
    if layout.plot_rotation % 2 == 1 {
        std::mem::swap(&mut wide, &mut high);
    }
    let unit = if layout.plot_paper_units == 0 {
        25.4
    } else {
        1.0
    };
    let (over, under) = (layout.plot_scale_numerator, layout.plot_scale_denominator);
    let named = layout
        .plot_flags
        .use_standard_scale
        .then(|| standard(layout.plot_scale_type))
        .flatten();
    let mut scale = match named {
        Some(named) => unit * named,
        None if over > 0.0 && under > 0.0 => unit * over / under,
        None => unit,
    };
    let window = Area {
        low: P2::new(layout.plot_window_min_x, layout.plot_window_min_y),
        high: P2::new(layout.plot_window_max_x, layout.plot_window_max_y),
    };
    let seen = match layout.plot_type {
        5 => None,
        4 if window.wide() > TINY && window.high() > TINY => Some(window),
        _ => Some(drawn),
    };
    let Some(seen) = seen else {
        let low = P2::new(layout.min_limits.0, layout.min_limits.1);
        let across = (layout.max_limits.0 - low.x).mul_add(scale, -wide).abs();
        let up = (layout.max_limits.1 - low.y).mul_add(scale, -high).abs();
        let by = if across < 1.0 && up < 1.0 {
            P2::new(-low.x * scale, -low.y * scale)
        } else {
            P2::new(left, bottom)
        };
        return Some(Place {
            wide,
            high,
            scale,
            by,
        });
    };
    let room = (wide - left - right, high - bottom - top);
    if layout.plot_scale_type == 0 {
        scale = (room.0 / seen.wide().max(TINY)).min(room.1 / seen.high().max(TINY));
    }
    let long = (seen.wide() * scale, seen.high() * scale);
    let free = (room.0 - long.0, room.1 - long.1);
    let at = if layout.plot_flags.plot_centered {
        P2::new(left + free.0 / 2.0, bottom + free.1 / 2.0)
    } else {
        P2::new(left + layout.plot_origin_x, bottom + layout.plot_origin_y)
    };
    Some(Place {
        wide,
        high,
        scale,
        by: P2::new(
            seen.low.x.mul_add(-scale, at.x),
            seen.low.y.mul_add(-scale, at.y),
        ),
    })
}

fn looking(port: &Viewport) -> Transform {
    let way = port.view_direction;
    let zoom = port.height / port.view_height.max(TINY);
    let back = Transform::from_translation(-port.view_target);
    let turned = if way.length() < TINY || way.x.hypot(way.y) < TINY * way.length() {
        back
    } else {
        let axes = Matrix3::arbitrary_axis(way * (1.0 / way.length())).transpose();
        back.then(&Transform::from_matrix(Matrix4::from_matrix3(axes)))
    };
    let center = Vector3::new(-port.view_center.x, -port.view_center.y, 0.0);
    turned
        .then(&Transform::from_matrix(Matrix4::rotation_z(
            port.twist_angle,
        )))
        .then(&Transform::from_translation(center))
        .then(&Transform::from_scale(zoom))
        .then(&Transform::from_translation(Vector3::new(
            port.center.x,
            port.center.y,
            0.0,
        )))
}

fn edge(doc: &CadDocument, port: &Viewport, go: &Transform) -> Vec<arc_cad::Step> {
    let own = doc.get_entity(port.clip_boundary_handle);
    let made = own.and_then(|own| super::shape(own, go, Pen::Dashed));
    if let Some(run) = made.and_then(|made| made.runs.into_iter().next()) {
        return run;
    }
    let way = Way::plane(go, super::UP, 0.0);
    let (x, y) = (port.width / 2.0, port.height / 2.0);
    let corners = [(-x, -y), (x, -y), (x, y), (-x, y)];
    let points: Vec<P2> = corners
        .iter()
        .map(|(x, y)| way.at(port.center.x + x, port.center.y + y))
        .collect();
    straight(&points, Ends::Shut)
}

fn through(
    painter: &mut Painter<'_>,
    page: &Page,
    port: &Viewport,
    place: &Place,
    model: &[Handle],
) {
    let doc = painter.doc;
    let go = place.go();
    let clip = edge(doc, port, &go);
    let window = area(clip.iter().flat_map(super::middles));
    painter.window = window;
    painter.frozen.clone_from(&port.frozen_layers);
    let zoom = port.height / port.view_height.max(TINY);
    let header = &doc.header;
    painter.pattern = header.linetype_scale
        * place.scale
        * if header.paper_space_linetype_scaling {
            1.0
        } else {
            zoom
        };
    painter.marks.push(Mark::Clip(clip.clone()));
    painter.sheet(model, &looking(port).then(&go));
    painter.marks.push(Mark::Free);
    painter.window = None;
    painter.frozen.clear();
    let borders = page
        .layout
        .as_ref()
        .is_some_and(|layout| layout.plot_flags.plot_viewport_borders);
    let parent = painter.look();
    if borders && let Some(look) = painter.seen(&port.common, &parent, Hidden::Skip) {
        painter.stroke(clip, &look);
    }
}

pub(super) fn bounds(doc: &CadDocument, handles: &[Handle]) -> Result<Area, String> {
    Ok(inked(doc, handles)?.unwrap_or(Area {
        low: P2::default(),
        high: P2::new(1.0, 1.0),
    }))
}

pub(super) fn inked(doc: &CadDocument, handles: &[Handle]) -> Result<Option<Area>, String> {
    let mut painter = Painter::new(doc)?;
    painter.pattern = 0.0;
    painter.sheet(handles, &Transform::identity());
    let marks = std::mem::take(&mut painter.marks);
    let found = marks.iter().filter_map(|mark| painter.area_of(mark));
    Ok(found.reduce(Area::joined))
}

fn areas(doc: &CadDocument, handles: &[Handle]) -> Result<Vec<Option<Area>>, String> {
    let mut painter = Painter::new(doc)?;
    painter.pattern = 0.0;
    Ok(handles
        .iter()
        .map(|handle| {
            painter.sheet(std::slice::from_ref(handle), &Transform::identity());
            let marks = std::mem::take(&mut painter.marks);
            marks
                .iter()
                .filter_map(|mark| painter.area_of(mark))
                .reduce(Area::joined)
        })
        .collect())
}

pub(super) fn centres(doc: &CadDocument, handles: &[Handle]) -> Result<Vec<Option<f64>>, String> {
    let middle = |area: Area| f64::midpoint(area.low.x, area.high.x);
    Ok(areas(doc, handles)?
        .into_iter()
        .map(|area| area.map(middle))
        .collect())
}

fn notes(painter: &Painter<'_>, page: &Page) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if !painter.missed.is_empty() {
        let list: Vec<String> = painter
            .missed
            .iter()
            .map(|(name, count)| format!("{count} x {name}"))
            .collect();
        out.push(format!("not plotted: {}", list.join(", ")));
    }
    if !painter.strange.is_empty() {
        let letters: String = painter.strange.iter().collect();
        out.push(format!("no such letters in the plot font: {letters}"));
    }
    let sheet = page
        .layout
        .as_ref()
        .map_or("", |layout| layout.plot_style_sheet.as_str());
    let known = [
        "",
        "none",
        "monochrome.ctb",
        "monochrome.stb",
        "acad.ctb",
        "acad.stb",
    ];
    if !known.contains(&sheet.to_ascii_lowercase().as_str()) {
        out.push(format!(
            "the plot style {sheet} is not in the file; black, with the line weights of the drawing"
        ));
    }
    out
}

fn opened(path: &Path) -> Result<CadDocument, String> {
    ink::open(path).map_err(|err| format!("{err}\n    fix: give a DXF or DWG drawing\n"))
}

pub fn plot(path: &Path, about: Option<&str>) -> Result<Option<Plotted>, String> {
    Ok(laid(&opened(path)?, about)?.map(|own| own.plotted))
}

pub fn plots(path: &Path) -> Result<Vec<Plotted>, String> {
    let doc = opened(path)?;
    let mut out = Vec::new();
    for page in printed(&doc, &pages(&doc)) {
        out.extend(laid(&doc, Some(&page.name))?.map(|own| own.plotted));
    }
    if out.is_empty() {
        out.extend(laid(&doc, None)?.map(|own| own.plotted));
    }
    Ok(out)
}

struct Laid {
    plotted: Plotted,
    place: Place,
    page: Page,
    model: Vec<Handle>,
}

fn laid(doc: &CadDocument, about: Option<&str>) -> Result<Option<Laid>, String> {
    let mut pages = pages(doc);
    let Some(index) = pick(doc, &pages, about)? else {
        return Ok(None);
    };
    let model = pages
        .last()
        .map_or_else(Vec::new, |page| page.handles.clone());
    let others = pages
        .iter()
        .enumerate()
        .filter(|(own, page)| *own != index && page.name != MODEL && filled(doc, page))
        .map(|(_, page)| page.name.clone())
        .collect();
    let page = pages.swap_remove(index);
    let colored = page.layout.as_ref().is_none_or(|layout| {
        !layout
            .plot_style_sheet
            .to_ascii_lowercase()
            .starts_with("monochrome")
    });
    let drawn = bounds(doc, &page.handles)?;
    let unit = ink::unit(doc.header.insertion_units);
    let own = page
        .layout
        .as_ref()
        .filter(|layout| page.name != MODEL || layout.plot_type != LAYOUT_PLOT)
        .and_then(|layout| place(layout, drawn));
    let place = own.unwrap_or_else(|| fitted(drawn, if page.name == MODEL { unit } else { 1.0 }));
    let mut painter = Painter::new(doc)?;
    painter.colored = colored;
    for port in ports(doc, &page) {
        through(&mut painter, &page, port, &place, &model);
    }
    painter.pattern = doc.header.linetype_scale * place.scale;
    painter.window = Some(Area {
        low: P2::default(),
        high: P2::new(place.wide, place.high),
    });
    painter.sheet(&page.handles, &place.go());
    let plotted = Plotted {
        size: named(place.wide, place.high),
        others,
        notes: notes(&painter, &page),
        name: page.name.clone(),
        plot: Plot {
            width: place.wide,
            height: place.high,
            marks: painter.marks,
            title: None,
            source: None,
            about: Vec::new(),
            smooth: true,
        },
    };
    Ok(Some(Laid {
        plotted,
        place,
        page,
        model,
    }))
}

#[cfg(test)]
#[path = "paper.test.rs"]
mod tests;
