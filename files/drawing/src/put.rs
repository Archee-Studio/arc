mod append;
mod pen;
mod place;

use std::path::Path;

use acadrust::{CadDocument, EntityType};
use arc_cad::{Camera, Hatch, Ink, Item, P2, Path2, Stroke, Words, entities, lone, reach, turned};
use arc_design::{Design, Value};
use arc_solid::Body;

use crate::ink;
use crate::judge::{Shot, fit, matched, rolled, same, shots, turned as rolled_by};
use crate::page::{Page, Seen};
use crate::ring::Area;
use crate::view::Layout;
use place::{Field, Spot, Want};

const SURE: f64 = 0.9;
const LIKELY: f64 = 0.45;

#[derive(Debug)]
pub enum Piece<'a> {
    View {
        design: &'a Design,
        bodies: &'a [Body],
        name: &'a str,
    },
    Sheet {
        page: &'a Page,
        name: &'a str,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum Stuck {
    #[error("{0}")]
    Sheet(#[from] crate::Broken),
    #[error("{0}")]
    Piece(String),
    #[error("{path} cannot be written with the new lines in it: {why}")]
    Write { path: String, why: String },
}

#[derive(Debug)]
pub struct Placed {
    pub bytes: Vec<u8>,
    pub said: Vec<String>,
}

struct Cut {
    items: Vec<Item>,
    size: f64,
    said: Vec<String>,
}

fn strokes(items: &[Item], size: f64) -> Vec<Stroke> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(stroke) if matches!(stroke.ink, Ink::Outline | Ink::Hidden) => {
                Some(Stroke {
                    ink: stroke.ink,
                    path: stroke.path.moved(size, 0.0, P2::default()),
                })
            }
            _ => None,
        })
        .collect()
}

fn seen_as(own: &[Stroke], shots: &[Shot], name: &str) -> Option<(Camera, P2)> {
    let named = Camera::named(name);
    let cut = name.starts_with("section") || name == "half";
    let mut best: Option<(f64, Camera, P2)> = None;
    for shot in shots.iter().filter(|shot| shot.cut.is_none()) {
        for turn in 0..4 {
            let mut made = rolled_by(&shot.strokes, turn);
            made.retain(|stroke| !cut || stroke.ink == Ink::Outline);
            let Some(found) = fit(own, &made) else {
                continue;
            };
            let camera = rolled(shot.camera, turn);
            let known = named.is_some_and(|own| same(own, camera));
            let score = found.score + if known { 0.02 } else { 0.0 };
            if best.as_ref().is_none_or(|old| score > old.0) {
                best = Some((score, camera, found.by));
            }
        }
    }
    let least = if cut { LIKELY } else { SURE };
    best.filter(|best| best.0 > least)
        .map(|(_, camera, by)| (camera, by))
}

fn bowed(paths: &[Path2]) -> Vec<(P2, f64)> {
    let mut out = Vec::new();
    for path in paths {
        match path {
            Path2::Arc { sweep, .. } => {
                let parts = if sweep.abs() > 3.0 { 2 } else { 1 };
                let share = 1.0 / f64::from(parts);
                for part in 0..parts {
                    let at = path.at(f64::from(part) * share);
                    out.push((at, (sweep * share / 4.0).tan()));
                }
            }
            path => out.push((path.at(0.0), 0.0)),
        }
    }
    out
}

fn copied(page: &Page, seen: &Seen, size: f64) -> Cut {
    let mut items: Vec<Item> = Vec::new();
    let own = seen.view.area;
    let grow = 0.1 * own.wide().hypot(own.high());
    let near = |p: P2| {
        p.x > own.low.x - grow
            && p.x < own.high.x + grow
            && p.y > own.low.y - grow
            && p.y < own.high.y + grow
    };
    let centers = seen.view.centers.iter().map(|path| (Ink::Center, path));
    let lines = seen.view.strokes.iter();
    let lines = lines
        .filter(|stroke| stroke.ink != Ink::Center)
        .map(|stroke| (stroke.ink, &stroke.path));
    items.extend(lines.chain(centers).map(|(ink, path)| {
        Item::Stroke(Stroke {
            ink,
            path: path.moved(size, 0.0, P2::default()),
        })
    }));
    let big = |p: P2| P2::new(p.x * size, p.y * size);
    for fill in &seen.view.fills {
        let loops = fill
            .iter()
            .map(|row| bowed(row).into_iter().map(|(p, bulge)| (big(p), bulge)));
        items.push(Item::Hatch(Hatch {
            loops: loops.map(Iterator::collect).collect(),
            turn: std::f64::consts::FRAC_PI_4,
            gap: 2.5,
            cross: false,
            phase: 0.0,
            origin: P2::default(),
        }));
    }
    let words = page.drawing.words.iter();
    let words = words.filter(|word| !word.paper && near(word.at) && !word.text.is_empty());
    items.extend(words.flat_map(|word| {
        word.text.lines().enumerate().map(|(row, text)| {
            let drop = f64::from(u32::try_from(row).unwrap_or(0)) * 1.6 * word.height;
            Item::Words(Words {
                at: big(word.at.shift(0.0, -drop)),
                text: text.to_owned(),
                height: word.height * size,
                turn: 0.0,
                anchor: arc_cad::Anchor::Left,
                ink: Ink::Text,
            })
        })
    }));
    let sizes = page.drawing.marks.iter();
    let sizes = sizes
        .filter(|mark| mark.spots.iter().all(|p| near(*p)))
        .count();
    let mut said = Vec::new();
    if sizes > 0 && !seen.table {
        said.push(format!(
            "its {sizes} sizes are not copied: they stay in the other file"
        ));
    }
    Cut {
        items,
        size: 1.0,
        said,
    }
}

fn blockers(page: &Page, window: Option<&ink::Window>) -> Vec<Area> {
    let mut out = page.free();
    let whole = |seen: &Seen| {
        let own = seen.view.area;
        let others = page.views.iter().map(|other| other.view.area);
        others.filter(|other| own.holds(other.middle())).count() > 1
    };
    let views = page.views.iter().filter(|seen| !whole(seen));
    out.extend(views.map(|seen| seen.view.area));
    out.extend(window.into_iter().flat_map(|window| window.over.iter()));
    out
}

struct Target {
    page: Page,
    doc: CadDocument,
    field: Field,
    zoom: f64,
}

impl Target {
    fn open(path: &Path) -> Result<Self, Stuck> {
        let page = Page::bare(path)?;
        let doc = ink::open(path)?;
        let window = ink::window(&doc);
        let blocks = blockers(&page, window.as_ref());
        let zoom = window.as_ref().map_or(1.0, |window| window.zoom);
        let limit = window.map(|window| window.area);
        let limit = limit.or_else(|| crate::view::frame(&page.drawing));
        let field = Field {
            blocks,
            limit,
            unit: 1.0 / zoom,
        };
        Ok(Self {
            page,
            doc,
            field,
            zoom,
        })
    }
}

fn layout(design: &Design, found: Option<Layout>, said: &mut Vec<String>) -> Layout {
    if let Some(found) = found {
        return found;
    }
    match design.root.hint("cad", "projection").and_then(Value::text) {
        Some("third") => Layout::Third,
        Some(_) => Layout::First,
        None => {
            said.push(
                "the sheet does not show its projection angle, so first angle was taken; set `cad = { projection = \"third\" }` for the other"
                    .to_owned(),
            );
            Layout::First
        }
    }
}

fn flat(camera: Camera, other: Camera, layout: Layout) -> Option<(P2, &'static str)> {
    let near = |a: arc_solid::V3, b: arc_solid::V3| (a - b).size() < 1e-6;
    let third = if layout == Layout::Third { 1.0 } else { -1.0 };
    if near(camera.up, other.up) {
        let side = other.right.dot(camera.toward);
        let side = if side.abs() < 0.5 { 1.0 } else { side * third };
        let word = if side > 0.0 { "right of" } else { "left of" };
        return Some((P2::new(side.signum(), 0.0), word));
    }
    if near(camera.right, other.right) {
        let side = other.up.dot(camera.toward);
        let side = if side.abs() < 0.5 { -1.0 } else { side * third };
        let word = if side > 0.0 { "above" } else { "below" };
        return Some((P2::new(0.0, side.signum()), word));
    }
    None
}

fn view(
    target: &Target,
    (design, bodies, name): (&Design, &[Body], &str),
) -> Result<(Cut, Vec<Want>), Stuck> {
    let page = &target.page;
    let mut said = Vec::new();
    let found = matched(page, design, bodies);
    let known = page.real().filter_map(|(index, seen)| {
        let pose = found
            .poses
            .get(index)?
            .as_ref()
            .filter(|pose| pose.known())?;
        Some((seen, found.camera(pose)?, pose.fit.by))
    });
    let known: Vec<(&Seen, Camera, P2)> = known.collect();
    let scale = known.first().map(|(seen, ..)| seen.scale);
    let scale = scale.or(page.scale).unwrap_or(1.0);
    let paper = target.zoom / scale;
    let (sheet, notes) = lone(design, bodies, name, Some(paper)).map_err(Stuck::Piece)?;
    said.extend(notes.into_iter().map(|note| note.0));
    let cut = Cut {
        items: sheet.items,
        size: 1.0 / target.zoom,
        said: Vec::new(),
    };
    let own = strokes(&cut.items, 1.0 / paper);
    let shown = shots(design, bodies, 0);
    let mut wants = Vec::new();
    if known.is_empty() {
        said.push(
            "no view on the sheet shows this part, so the new one lines up with nothing".to_owned(),
        );
    } else if let Some((camera, by)) = seen_as(&own, &shown, name) {
        let layout = layout(design, found.layout, &mut said);
        for turn in 0..4_usize {
            let own = rolled(camera, turn);
            let by = rolled_by(
                &[Stroke {
                    ink: Ink::Outline,
                    path: Path2::Line(P2::default(), by),
                }],
                turn,
            );
            let by = by.first().map_or(by_zero(), |line| line.path.at(1.0));
            for (seen, other, off) in &known {
                let Some((way, word)) = flat(own, *other, layout) else {
                    continue;
                };
                let low = seen.view.area.low;
                wants.push(Want {
                    turn,
                    way,
                    word: format!("{word} {}", seen.name),
                    shift: P2::new(
                        (off.x - by.x).mul_add(1.0 / scale, low.x),
                        (off.y - by.y).mul_add(1.0 / scale, low.y),
                    ),
                    from: seen.view.area,
                });
            }
        }
    } else if name != "iso" {
        said.push(format!(
            "`{name}` is not in line with any view on the sheet"
        ));
    }
    let name = match layout_word(found.layout) {
        Some(word) if !wants.is_empty() => format!("{name} at {} in {word} angle", ratio(scale)),
        _ => format!("{name} at {}", ratio(scale)),
    };
    said.insert(0, name);
    Ok((Cut { said, ..cut }, wants))
}

const fn by_zero() -> P2 {
    P2 { x: 0.0, y: 0.0 }
}

const fn layout_word(layout: Option<Layout>) -> Option<&'static str> {
    match layout {
        Some(Layout::First) => Some("first"),
        Some(Layout::Third) => Some("third"),
        None => None,
    }
}

fn ratio(scale: f64) -> String {
    let short = crate::page::short;
    if scale >= 1.0 {
        format!("1:{}", short(scale))
    } else {
        format!("{}:1", short(1.0 / scale))
    }
}

fn shifted(cut: &Cut, spot: &Spot) -> Vec<Item> {
    let by = P2::new(spot.shift.x / cut.size, spot.shift.y / cut.size);
    let turn = f64::from(u32::try_from(spot.turn).unwrap_or(0)) * std::f64::consts::FRAC_PI_2;
    cut.items
        .iter()
        .map(|item| turned(item, turn, by))
        .collect()
}

pub fn put(into: &Path, piece: &Piece<'_>, at: Option<P2>) -> Result<Placed, Stuck> {
    let mut target = Target::open(into)?;
    let (cut, wants) = match piece {
        Piece::View {
            design,
            bodies,
            name,
        } => view(&target, (design, bodies, name))?,
        Piece::Sheet { page, name } => {
            let (_, seen) = page.pick(name).map_err(Stuck::Piece)?;
            let size = if seen.table {
                1.0
            } else {
                seen.scale / target.page.scale.unwrap_or(1.0)
            };
            let mut cut = copied(page, seen, size);
            cut.said.insert(0, (*name).to_owned());
            (cut, Vec::new())
        }
    };
    let frame = |turn: usize| {
        let spot = Spot {
            turn,
            ..Spot::default()
        };
        let (low, high) = reach(&shifted(&cut, &spot))?;
        let size = |p: P2| P2::new(p.x * cut.size, p.y * cut.size);
        Some(Area {
            low: size(low),
            high: size(high),
        })
    };
    let Some(own) = frame(0) else {
        return Err(Stuck::Piece("this view is empty\n".to_owned()));
    };
    let first = target.page.real().next().map(|(_, seen)| seen.view.area);
    let spot = place::found(&target.field, &frame, (own, first), &wants, at);
    let items = shifted(&cut, &spot);
    let size = cut.size / ink::factor(&target.doc);
    let fresh = entities(&items, size).map_err(Stuck::Piece)?;
    let mut said = cut.said.clone();
    if let Some(head) = said.first_mut() {
        let low = P2::new(own.low.x + spot.shift.x, own.low.y + spot.shift.y);
        let low = if spot.turn == 0 {
            low
        } else {
            frame(spot.turn).map_or(low, |own| own.low.shift(spot.shift.x, spot.shift.y))
        };
        let place = crate::page::spot(low);
        *head = format!("{head}, {}, its corner at {place}", spot.word);
    }
    let inked = pen::inked(&target.doc, fresh, &mut said);
    let path = into.to_string_lossy().into_owned();
    let count = inked.entities.len();
    let before = target.doc.model_space_entities().count();
    let wrong = |why: String| Stuck::Write {
        path: path.clone(),
        why,
    };
    let bytes = append::written(into, &mut target.doc, inked).map_err(wrong)?;
    let after = append::counted(into, &bytes).map_err(wrong)?;
    if after != before + count {
        return Err(wrong(format!(
            "it would hold {after} lines and texts where {} belong",
            before + count
        )));
    }
    Ok(Placed { bytes, said })
}

#[derive(Default)]
struct Inked {
    entities: Vec<EntityType>,
    lines: Vec<Ink>,
}
