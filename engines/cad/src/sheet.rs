mod align;
mod axis;
mod axle;
mod block;
pub(crate) mod clear;
mod deal;
mod detail;
mod draft;
mod draw;
mod etch;
mod facing;
mod fastener;
mod hatch;
mod helix;
mod knurl;
mod ledger;
mod level;
mod lines;
mod look;
mod mate;
mod middle;
mod mount;
mod note;
mod open;
mod order;
mod own;
mod pack;
mod parts;
mod plan;
mod ring;
mod rolling;
mod short;
mod side;
mod symbol;
mod table;
mod title;
mod unshown;
mod whole;
mod window;

use std::sync::Arc;

use arc_design::Design;
use arc_solid::{Body, Box3, Shape, V3};

use crate::camera::Camera;
use crate::check::{Told, faults as faulted};
use crate::clash::clashes;
use crate::dead::live;
use crate::flat::{Box2, P2, Stroke, bounds};
use crate::marks::{Plate, Size, Sketch, Style, Written, aside, chain, far, held, measure};
use crate::paper::{ROW, ROWS, Sheet};
use crate::sight::{Glimpse, Plane, Trace};
use crate::signs::{Mark, read};
use crate::standard::{Look, Margins, commas, ruled};
use crate::thread::{self, Thread};
use crate::tongue::Tongue;
use crate::wrap::sheet_hint;
pub use align::Around;
use block::{clamp_sheet, slide_numbers};
pub(crate) use detail::clipped;
pub use draft::Inputs;
pub use fastener::regular_hex;
use look::Memo;
pub use look::{Pass, project};
use order::Order;
use own::settled;
use pack::{Pack, Room};

pub(crate) use note::SIZE_LEFT_OUT;
pub use note::{ERROR, Note};
use plan::{Cell, SHEETS};
pub(crate) use plan::{extent, span};
pub use whole::{Gap, Lack, Spin, drive, gaps, handed, numbered, paged, shafts, tallied};

struct View {
    name: String,
    camera: Camera,
    strokes: Vec<Stroke>,
    shades: Vec<(Vec<P2>, f64, [f32; 3])>,
    cut: Vec<(hatch::Tone, Vec<crate::section::Loop>)>,
    centers: Vec<lines::Center>,
    sizes: Vec<Size>,
    title: Option<String>,
    cell: (i32, i32),
    planes: Vec<(Plane, Option<Box3>)>,
    at: Option<f64>,
    scale: Option<f64>,
    fold: Option<facing::Fold>,
    tips: Vec<Glimpse>,
    traces: Vec<Trace>,
    owners: Vec<Option<Arc<str>>>,
    axes: Vec<axis::Axis>,
    faced: Vec<Option<Arc<str>>>,
    marks: Vec<Mark>,
    sketch: Option<Sketch>,
    note: Option<String>,
}

fn letter(index: usize) -> char {
    ('A'..='Z').nth(index).unwrap_or('Z')
}

struct Laid {
    sheet: Sheet,
    notes: Vec<Note>,
    fits: bool,
    room: Option<Room>,
}

#[must_use]
pub fn compose(design: &Design, bodies: &[Body], inputs: Inputs<'_>) -> (Sheet, Vec<Note>) {
    let live = live(design, bodies);
    let (design, bodies) = live.as_ref().map_or((design, bodies), |(design, bodies)| {
        (design, bodies.as_slice())
    });
    let custom_layers = sheet_hint(&design.root, "layers").is_some()
        || sheet_hint(&design.root, "standard")
            .and_then(|value| value.field("layers"))
            .is_some();
    let mut unknown = Vec::new();
    let mut design = ruled(design, &mut unknown);
    whole::fill(&mut design.root, bodies.len());
    let design = &design;
    let look = Look::read(&design.root, &mut unknown);
    let (threads, wrong) = thread::read(&design.root);
    let shaped = (!threads.is_empty()).then(|| thread::shaped(bodies, &threads));
    let bodies = shaped.as_deref().unwrap_or(bodies);
    let memo = &mut Memo::default();
    let first = lay(design, bodies, &threads, (inputs, None), memo);
    let mut again = |r| lay(design, bodies, &threads, (inputs, Some(r)), memo);
    let more = first.room.and_then(|r| {
        let m = again(r);
        let g = match r {
            Room::At(_, s) if !m.fits => again(Room::Under(s)),
            _ => m,
        };
        (g.fits && hatch::keep_extra(&design.root, first.sheet.scale, g.sheet.scale)).then_some(g)
    });
    let Laid {
        mut sheet,
        mut notes,
        ..
    } = more.unwrap_or(first);
    clamp_sheet(&mut sheet);
    plan::space_rows(
        &mut sheet.items,
        sheet.text,
        Box2 {
            low: P2::new(look.margins.left, look.margins.bottom),
            high: P2::new(
                sheet.width - look.margins.right,
                sheet.height - look.margins.top,
            ),
        },
    );
    slide_numbers(&mut sheet);
    clamp_sheet(&mut sheet);
    notes.extend(unknown.into_iter().chain(wrong).map(Note));
    let mixed = clashes(&sheet).into_iter();
    let mut faults: Vec<Told> = mixed.map(|say| Told::fault("text", say)).collect();
    faults.extend(faulted(&sheet));
    sheet.told.extend(faults);
    let said = sheet.told.iter().filter_map(Told::say);
    notes.extend(said.map(|say| Note(say.to_owned())));
    if look.comma {
        commas(&mut sheet.items);
        commas(&mut sheet.frame);
    }
    let mut look = look;
    if !custom_layers && bodies.len() > 1 && sheet.scale <= 0.5 + 1e-9 {
        look.tighten_dense();
    }
    look.set_shade_tints(sheet.look.shade_tints().to_vec());
    sheet.look = look;
    (sheet, notes)
}

fn lay(
    design: &Design,
    bodies: &[Body],
    threads: &[Thread],
    (inputs, room): (Inputs<'_>, Option<Room>),
    memo: &mut Memo,
) -> Laid {
    let mut order = Order {
        root: &design.root,
        plate: Plate::new(&design.root, bodies),
        notes: Vec::new(),
        told: Vec::new(),
        owed: Vec::new(),
        more: None,
    };
    order.unknown();
    let reach = bodies
        .iter()
        .filter_map(Body::bounds)
        .reduce(|a, b| a.joined(&b))
        .unwrap_or(Box3 {
            low: V3::default(),
            high: V3::default(),
        });
    let written = Written::new(&design.root);
    let only = order.texts("dims").filter(|names| !names.is_empty());
    let quiet = order.flag("dims") == Some(false) || order.flag("auto") == Some(false);
    let (fits, owners) = if bodies.len() > 1 && !quiet {
        mate::fits(&design.root, bodies, only.as_deref(), &written)
    } else {
        (Vec::new(), Vec::new())
    };
    let named = order.texts("views");
    let extra = hatch::extra(&design.root, bodies, &fits, named.as_deref());
    let ghost = extra
        .as_deref()
        .filter(|_| room.is_none())
        .and_then(|name| {
            let camera = Camera::named(name)?;
            let cell = if name == "section_top" {
                (1, 0)
            } else {
                (0, 2)
            };
            Some(pack::Ghost {
                camera,
                cell,
                reach,
            })
        });
    order.more = extra.clone().filter(|_| room.is_some());
    let (mut views, fills) =
        symbol::views_or_look(&mut order, bodies, &reach, threads, &fits, memo);
    let partial_wrong = detail::partial(&design.root, bodies, &mut views);
    order.notes.extend(partial_wrong.into_iter().map(Note));
    let alone = match bodies {
        [body] => Some(body),
        _ => None,
    };
    let full = reach;
    let reach = alone.map_or(reach, |_| deal::extent(&views, reach));
    let lettered = |view: &&View| {
        let title = view.title.as_deref();
        title.is_some_and(|title| title.contains('-'))
    };
    let known = (views.iter().filter(lettered).count(), order.third());
    let wrong = facing::facing(&design.root, bodies, &mut views, known);
    order.notes.extend(wrong.into_iter().map(Note));
    deal::pitches(&design.root, &mut views);
    middle::middles(&design.root, &mut views);
    let bent = bodies.iter().flat_map(|body| &body.leaves).any(|leaf| {
        !leaf.fill
            && matches!(leaf.shape, Shape::Turn { sweep, .. } if sweep < std::f64::consts::TAU)
    });
    let mut chained = false;
    let mut sizes = Vec::new();
    if bodies.len() == 1 && !quiet {
        let (found, wrong) = measure(
            &design.root,
            only.clone(),
            order.plate.as_ref(),
            threads,
            alone,
        );
        sizes = found;
        facing::own(&mut views, &mut sizes);
        let body = alone.filter(|_| order.plate.is_none());
        far(body, &mut sizes, &written);
        order.notes.extend(wrong.into_iter().map(Note));
    }
    if let ([body], None, None, false) = (bodies, &only, &order.plate, quiet) {
        let found = (!bent).then(|| chain(&design.root, body, &reach, &sizes, &written));
        if let Some(found) = found.flatten() {
            sizes = found;
            chained = true;
        }
        let whole = draft::overall(bodies, &reach, &written).into_iter();
        let whole = whole.filter(|_| !chained && !bent);
        let mut all: Vec<Size> = sizes.iter().cloned().chain(whole).collect();
        aside(body, all.iter_mut());
        order.told.extend(held(body, &reach, &all));
    }
    let turn = order.length("turn").unwrap_or(0.0);
    draft::centres(&mut order, &mut views, turn);
    let auto = !quiet && only.is_none();
    sizes = draft::sketch(
        &mut order,
        &mut views,
        sizes,
        (turn, auto, bodies.len() > 1),
        &written,
        inputs,
    );
    let mut wrong = Vec::new();
    let style = Style::read(&design.root, &mut wrong);
    order.notes.extend(wrong.into_iter().map(Note));
    let many = bodies.len() > 1;
    let mut whole: Vec<String> = Vec::new();
    if !quiet && only.is_none() && (many || (!bent && !chained && order.plate.is_none())) {
        let extra = draft::overall(bodies, &reach, &written);
        whole = ledger::whole(&extra, bodies.len());
        sizes.extend(deal::uncovered(extra, &sizes));
    }
    if !quiet && many {
        sizes.extend(lines::gaps(design, bodies, only.as_deref(), &written));
        if only.is_none() {
            let axles = axle::axles(bodies);
            let tails = mate::tails(&design.root, bodies, &axles, &written);
            sizes.extend(mount::sizes(
                bodies,
                &axles,
                tails,
                (reach, &sizes),
                &written,
            ));
        }
    }
    let (marks, wrong) = read(&design.root, bodies.len());
    order.notes.extend(wrong.into_iter().map(Note));
    for size in &mut sizes {
        if let Size::Round { path, own, .. } = size {
            *own |= marks.iter().any(|mark| mark.axis && mark.path == *path);
        }
    }
    let unseated = deal::seated(&mut views, fits, turn);
    let fix = ledger::cut(extra.as_deref(), || {
        let names: Vec<&str> = views.iter().map(|view| view.name.as_str()).collect();
        hatch::mend(&design.root.path, &names, &unseated, &axle::axles(bodies))
    });
    let unseated: Vec<String> = unseated
        .iter()
        .map(|size| ledger::named(size).to_owned())
        .collect();
    let slices = deal::sliced(&sizes);
    let (mut lost, gone) = deal::hand_out(&mut views, sizes, &reach, alone);
    deal::repeated(&mut views, &slices);
    if (!gone.is_empty() || full != reach) && !quiet && only.is_none() {
        lost.extend(deal::whole(&mut views, &reach, &written));
    } else {
        lost.extend(gone);
    }
    if let (Some(body), true, true) = (alone, auto, order.plate.is_none()) {
        aside(body, views.iter_mut().flat_map(|view| &mut view.sizes));
    }
    let path = &order.root.path;
    order.owed = ledger::seats(&unseated, &owners, path, &fix);
    order.owed.extend(ledger::sizes(&lost));
    let lost = ledger::told(&unseated, &lost, &fix);
    order.told.extend(lost.map(|say| Told::fault(path, say)));
    let folded = views.iter().filter(|view| view.fold.is_some()).count();
    let sections = views.iter().filter(lettered).count() + folded;
    let wrong = detail::details(&design.root, &mut views, sections);
    order.notes.extend(wrong.into_iter().map(Note));
    draft::steer_sizes(&design.root, &mut views, bodies.len());
    let (rows, tags) = if bodies.len() > 1 {
        let (rows, tags, lost) = block::list(&design.root, bodies);
        order.owed.extend(ledger::rows(&lost, &design.root.path));
        (rows, tags)
    } else {
        (Vec::new(), Vec::new())
    };
    if order.third() {
        for view in &mut views {
            if matches!(view.name.as_str(), "top" | "bottom" | "edge below") {
                view.cell.0 = -view.cell.0;
            } else if matches!(view.name.as_str(), "left" | "right" | "edge") {
                view.cell.1 = -view.cell.1;
            }
        }
    }
    deal::turned(&mut views, turn);
    let (unseen, owed) = ledger::share(&mut views, marks, turn);
    order.notes.extend(unseen);
    order.owed.extend(owed);
    let wrong = short::shorten(&design.root, &mut views, &reach);
    order.notes.extend(wrong.into_iter().map(Note));
    View::own_all(&mut views, &design.root, bodies);
    let tags = block::joined(tags, &mut order, bodies);
    unshown::blind(&tags, &mut views, bodies);
    let mut ranks: Vec<usize> = (0..views.len()).collect();
    ranks.sort_by_key(|i| views.get(*i).map(|v| v.cell != (0, 0)));
    let seats: Vec<_> = ranks
        .iter()
        .filter_map(|i| views.get(*i))
        .map(|v| block::Seat {
            tips: &v.tips,
            round: bounds(&v.strokes).map_or(0.0, |b| b.high.x - b.low.x + b.high.y - b.low.y),
            slant: v.name == "iso",
        })
        .collect();
    let (dealt, unseen) = block::deal(tags, &seats);
    let mut dealt: Vec<_> = ranks.iter().zip(dealt).collect();
    dealt.sort_by_key(|(i, _)| **i);
    let tags: Vec<Vec<block::Tag>> = dealt.into_iter().map(|(_, t)| t).collect();
    let framed = order.flag("frame").unwrap_or(true);
    let count = order.count(&rows);
    let front = side::Front {
        root: &design.root,
        rows,
        from: count.from,
        many: views
            .iter()
            .filter(|view| {
                view.at.is_none() && view.scale.is_none() && !view.name.starts_with("partial ")
            })
            .count()
            > 1,
    };
    let mut wrong = Vec::new();
    let tongue = Tongue::read(&design.root, &mut wrong);
    let said = ["title", "notes", "tables", "dims", "marks"].map(|name| order.hint(name));
    let said = said.into_iter().flatten().flat_map(side::texts);
    let all = front
        .names(tongue)
        .chain([tongue.say(&block::label(&design.root))])
        .chain(said.map(|text| tongue.say(&text)));
    wrong.extend(tongue.check(all.collect::<Vec<_>>().into_iter()));
    order.notes.extend(wrong.into_iter().map(Note));
    let fixed = order.length("scale");
    let paper = order
        .texts("sheet")
        .and_then(|names| names.first().copied());
    let units = title::unit_system(&design.root);
    let mut choices = match room {
        Some(Room::At(paper, scale)) => vec![(paper, scale)],
        Some(Room::Under(most)) => plan::choices_for(fixed, paper, units)
            .into_iter()
            .filter(|(_, s)| *s <= most + 1e-9)
            .collect(),
        None => plan::choices_for(fixed, paper, units),
    };
    if choices.is_empty() {
        let known = SHEETS.map(|(name, ..)| name).join(", ");
        order.notes.push(Note(format!(
            "the sheet must be one of {known}; A3 was used"
        )));
        choices = plan::choices_for(fixed, None, units);
    }
    let pack = Pack {
        views: &views,
        tags: &tags,
        front: framed.then_some(&front),
        margins: Margins::read(&design.root),
        written: &written,
        style,
        turn,
        form: order.form(style.number),
        tongue,
        count: &count,
        asm: many,
        rings: &memo.rings,
        fills: fills.as_ref(),
        rows: if fixed.is_some() || paper.is_some() {
            &ROWS
        } else {
            &[ROW]
        },
    };
    let packed = pack.lay(&choices);
    let room = ghost.map(|ghost| {
        let at =
            plan::paper(&packed.sheet.name).filter(|_| packed.fits && pack.room(&packed, &ghost));
        let scale = packed.sheet.scale;
        at.map_or(Room::Under(scale), |paper| Room::At(paper, scale))
    });
    let (mut sheet, fits, wrong, numbers) = (packed.sheet, packed.fits, packed.wrong, packed.order);
    order.notes.extend(wrong.into_iter().map(Note));
    order
        .notes
        .extend(pack.sized(&choices, &sheet, (fits, fixed)));
    let place = |old: &usize| numbers.iter().position(|own| own + 1 == *old);
    let mut places: Vec<usize> = unseen.iter().filter_map(place).collect();
    places.sort_unstable();
    let places: Vec<String> = places
        .iter()
        .map(|at| (at + count.from).to_string())
        .collect();
    if let Some((told, gap)) = ledger::unseen(&places, &order.root.path) {
        order.told.push(told);
        order.owed.push(gap);
    }
    let lost = ledger::overall(&whole, &sheet.items);
    order
        .told
        .extend(lost.map(|say| Told::fault(&order.root.path, say)));
    order.owed.extend(ledger::dropped(&views, &sheet.items));
    order
        .owed
        .extend(ledger::media(&design.root, &sheet.items, &written));
    order.owed.extend(whole::audit(&design.root, bodies));
    order
        .notes
        .extend(ledger::part_layers(&design.root, &mut sheet.parts));
    sheet.title = Some(title::caption(&design.root, tongue));
    sheet.told = order.told;
    sheet.owed = order.owed;
    Laid {
        sheet,
        notes: order.notes,
        fits,
        room,
    }
}
