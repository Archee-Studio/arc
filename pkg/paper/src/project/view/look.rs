mod cuts;
mod explode;
mod iso;
mod memo;
mod project;
mod shade;

use arc_machine::Value;
use arc_kernel::solid::{Body, Box3};

pub(crate) use crate::layout::order::Order;
pub(crate) use crate::layout::sheet::{Note, Size, View, letter, settled};
use crate::project::hatch::{self, Tone, etch};
use crate::project::part::{axle, fastener, helix, mate, rolling};
pub(crate) use crate::project::part::{axle::Axle, thread::Thread};
use super::camera::Camera;
use super::lines::{self, Held};
use super::level;
use super::open::{self, Piece, Side, Spot};
use super::sections;
use super::sight::Plane;
use super::skin::skins;
pub(crate) use self::cuts::{Bench, Shot};
use self::cuts::{UNNAMED, body_material, cover_view, name_cuts, solid, whole};
pub(crate) use self::cuts::whole as whole_flag;
pub(crate) use self::memo::Memo;
use self::memo::{Key, Plain, Task, peeked};
pub(crate) use self::project::{Pass, project};

pub(crate) fn look<'a>(
    order: &mut Order<'_>,
    bodies: &'a [Body],
    reach: &Box3,
    threads: &[Thread],
    fits: &[Size],
    memo: &mut Memo,
) -> (Vec<View>, level::FillSet<'a>) {
    let known = order.notes.len();
    let axles = if bodies.len() > 1 {
        axle::axles(bodies)
    } else {
        Vec::new()
    };
    let scene = (bodies, axles.as_slice(), reach);
    let (views, fills) = shown(order, scene, threads, fits, (&[], memo));
    let lost = axle::unseen(&views, bodies);
    if lost.is_empty() || order.hint("open").is_some() {
        return (views, fills);
    }
    let spots = axle::laid(&views, bodies, &axles, &lost);
    if spots.is_empty() {
        return (views, fills);
    }
    order.notes.truncate(known);
    shown(order, scene, threads, fits, (&spots, memo))
}

fn shown<'a>(
    order: &mut Order<'_>,
    (bodies, axles, reach): (&'a [Body], &[Axle], &Box3),
    threads: &[Thread],
    fits: &[Size],
    (laid, memo): (&[Spot], &mut Memo),
) -> (Vec<View>, level::FillSet<'a>) {
    let single = bodies.len() == 1;
    let hidden = order.hidden().unwrap_or(single);
    let bar = |index: usize, body: &Body| {
        !single && (solid(body) || axles.iter().any(|a| a.owns(index)))
    };
    let keep: Vec<bool> = bodies
        .iter()
        .enumerate()
        .map(|(i, b)| whole(order.root, b).unwrap_or_else(|| bar(i, b)))
        .collect();
    let plain: Vec<String> = order
        .root
        .walk()
        .filter(|n| {
            let worm = n.hint("cad", "kind").and_then(Value::text) == Some("worm");
            n.hint("cad", "hatch").and_then(Value::flag).map_or(worm, |on| !on)
        })
        .map(|n| n.path.clone())
        .collect();
    let rooms = if single || order.hidden().is_some() {
        Vec::new()
    } else {
        crate::project::view::keep::rooms(bodies)
    };
    let named: Vec<(String, Vec<String>)> = order
        .root
        .walk()
        .skip(1)
        .filter(|n| n.hint("cad", "hidden").and_then(Value::flag) == Some(true))
        .map(|n| (n.path.clone(), iso::views_of(n)))
        .collect();
    let (etches, wrong) = etch::read(order.root);
    order.notes.extend(wrong.into_iter().map(Note));
    let (helices, wrong) = helix::read(order.root);
    order.notes.extend(wrong.into_iter().map(Note));
    let hexes = fastener::read(order.root);
    let rollings = rolling::read(order.root);
    let side = order.side();
    let order_has_half = order.hint("half").is_some();
    let with_extrude_mask = !matches!(
        crate::layout::rules::standard::resolve(order.root).standard,
        crate::layout::rules::standard::StandardId::Tcvn
    );
    let shaded = order.flag("shaded");
    let (mut names, auto_sections) = order.views(bodies);
    let (sections, section_wrong) = match order.hint("sections") {
        Some(given) => sections::parse(Some(given)),
        None => (
            auto_sections
                .into_iter()
                .map(sections::CutSpec::At)
                .collect(),
            Vec::new(),
        ),
    };
    order.notes.extend(section_wrong.into_iter().map(Note));
    if bodies.len() > 1 && order.hint("views").is_none() {
        names = hatch::opened(bodies, names, &mate::axes(fits));
    }
    if bodies.len() > 1 && order.hint("section_path").is_none() {
        axle::turned(&mut names, axles, &mut order.notes);
    }
    if let Some(m) = &order.more
        && !names.contains(m)
    {
        names.push(m.clone());
    }
    let opened_up = names
        .iter()
        .any(|name| name.starts_with("section") || iso::is_half(name));
    let bores =
        single && order.flag("hidden") == Some(false) && !opened_up && order.hint("open").is_none();
    let mut route = order.told(open::route(order.root)).flatten();
    if route.is_some() && !names.iter().any(|name| name == "section") {
        let text = "cad.section_path bends the view `section`; add it to cad.views";
        order.notes.push(Note(text.to_owned()));
        route = None;
    }
    let mark = letter(sections.len());
    let mut views = Vec::new();
    let mut spare = if names.iter().any(|name| name == "back") { 3 } else { 2 };
    let main = ["front", "section", "section_front", "half"]
        .into_iter()
        .find(|wanted| names.iter().any(|name| name == wanted))
        .or_else(|| names.first().map(String::as_str));
    let multi_cut = names
        .iter()
        .filter(|name| name.starts_with("section") && name.as_str() != "section_top")
        .count()
        + sections.len()
        > 1;
    let (mut spots, wrong) = open::broken(order.root);
    spots.extend(laid.iter().cloned());
    order.notes.extend(wrong.into_iter().map(Note));
    let fixed: Vec<bool> = bodies
        .iter()
        .map(|body| whole(order.root, body) == Some(true))
        .collect();
    if !single {
        spots = peeked(order, bodies, (&names, &fixed, axles), spots);
    }
    let media = order.told(level::read(order.root)).unwrap_or_default();
    let scale = order
        .length("scale")
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(1.0);
    let threads: Vec<Thread> = threads.iter().map(|own| own.spaced(scale)).collect();
    let threads = threads.as_slice();
    let (apart, hid) = open::joined(spots, bodies, &fixed, &names, scale);
    spots = apart;
    order.notes.extend(hid.into_iter().map(Note));
    let mut used = vec![false; spots.len()];
    let mut tasks = Vec::with_capacity(names.len());
    let turn_hint = order.hint("turn");
    for name in &names {
        let given = order.plate.as_ref().and_then(|plate| plate.camera(name));
        let Some(camera) = given
            .or_else(|| Camera::named(name))
            .map(|cam| crate::layout::deal::turn::rolled_camera(turn_hint, name, cam))
        else {
            continue;
        };
        let cell = match name.as_str() {
            name if Some(name) == main => (0, 0),
            "top" | "section_top" | "edge below" => (1, 0),
            "bottom" => (-1, 0),
            "left" | "section_left" | "edge" => (0, 1),
            "right" | "section_right" => (0, -1),
            "back" => (0, 2),
            name if iso::cell_for(name).is_some() => iso::cell_for(name).unwrap_or((0, 0)),
            _ => {
                spare += 1;
                (0, spare - 1)
            }
        };
        let cut = name.starts_with("section");
        let own: Vec<String> = rooms
            .iter()
            .filter(|_| !cut)
            .cloned()
            .chain(
                named
                    .iter()
                    .filter(|(_, views)| (views.is_empty() && !cut) || views.iter().any(|own| iso::stands_for(own, name, &names)))
                    .map(|(path, _)| path.clone()),
            )
            .collect();
        let half_view = iso::is_half(name);
        let key = Key {
            name: name.clone(),
            hidden: hidden && name != "iso" && !half_view,
            bores: (bores || !own.is_empty()) && name != "iso" && !half_view,
            rooms: own,
            upper: half_view && side == Side::Lower,
        };
        let cached = memo.get(&key, &spots);
        let plain = if cached.is_some() {
            Plain::default()
        } else {
            memo.plain_for(&key)
        };
        tasks.push(Task {
            name: name.clone(),
            camera,
            cell,
            key,
            cached,
            plain,
        });
    }
    let root = order.root;
    let shorts = std::sync::Mutex::new(Vec::<String>::new());
    let built = crate::project::view::share::share_lpt(&tasks, Task::weight, |task| {
        let name = task.name.as_str();
        let camera = task.camera;
        let cut = name.starts_with("section");
        let shot = Shot {
            root,
            bodies,
            keep: &keep,
            excluded: &[],
            plain: &plain,
            rooms: &task.key.rooms,
            threads,
            etches: &etches,
            helices: &helices,
            hexes: &hexes,
            rollings: &rollings,
            upper: task.key.upper,
            level: cut,
            flat: false,
            camera,
            hidden: task.key.hidden,
            bores: task.key.bores,
        };
        let plane = cut.then(|| {
            let (best, count) = axle::best(axles, camera.toward);
            let at = if count == 0 && matches!(name, "section_left" | "section_right") {
                reach.middle()
            } else {
                best.at
            };
            Plane {
                at,
                toward: camera.toward,
            }
        });
        let here = |spot: &&Spot| {
            spot.mode() == open::Mode::Section
                && spot.shows(name)
                && plane.is_none_or(|own| own.holds(&spot.around))
        };
        let local_pieces: Vec<(Plane, Piece)> = spots
            .iter()
            .filter(here)
            .filter_map(|spot| {
                let piece = spot.piece(&camera, 0.0);
                Some((piece.plane?, piece))
            })
            .collect();
        let local: Vec<(Plane, Option<Box3>)> = spots
            .iter()
            .filter(here)
            .filter_map(|spot| {
                let plane = spot.piece(&camera, 0.0).plane?;
                Some((plane, Some(spot.around)))
            })
            .collect();
        let iso_plan = (name == "iso").then(|| iso::plan(bodies, &keep, &spots, reach, &camera));
        let view_bodies = iso_plan
            .as_ref()
            .and_then(|p| p.bodies.as_deref())
            .unwrap_or(bodies);
        let shot = Shot {
            bodies: view_bodies,
            ..shot
        };
        let bent = route.as_ref().filter(|_| name == "section");
        let hcut = iso::half_cut(name, &camera, &sections).map(|(_, p)| p);
        let (made, own_used, fresh) = if let Some((made, own)) = &task.cached
            && iso_plan.as_ref().is_none_or(|p| p.bodies.is_none() && p.octant.is_none())
            && hcut.is_none()
        {
            (made.clone(), own.clone(), None)
        } else {
            let mut all = vec![false; spots.len()];
            let mut local_plain = task.plain.clone();
            let made = if let Some(route) = bent {
                shot.part(&open::stepped(route, reach, &camera))
            } else if iso::is_half(name) {
                let hs = iso::half_side(name, side, order_has_half);
                shot.part(&open::half_at(reach, &camera, hs, hcut.map(|p| p.at)))
            } else if let Some(p) = iso_plan.as_ref().filter(|p| p.bodies.is_some() || p.octant.is_some()) {
                for (s, f) in spots.iter().zip(&mut all) { *f |= s.shows(name); }
                let mut exp = shot.take(None);
                if p.is_explode { exp.strokes.extend(p.trails.iter().cloned()); }
                exp
            } else {
                let base = local_plain.made(&task.key, || shot.take(plane));
                if let Some(plane) = plane {
                    let bench = Bench {
                        name,
                        bodies,
                        keep: &keep,
                        spots: &spots,
                        camera,
                        plane,
                    };
                    bench.lay(
                        base,
                        &mut all,
                        scale,
                        &|keep| Shot { keep, ..shot }.take(Some(plane)),
                        &|unmask, prefer| shot.take_exterior(unmask, prefer),
                    )
                } else {
                    cover_view(
                        shot,
                        base,
                        (name, &spots, &fixed),
                        (&mut local_plain, &task.key, &mut all),
                        scale,
                    )
                }
            };
            let own: Vec<bool> = spots
                .iter()
                .zip(&all)
                .filter(|(spot, _)| spot.shows(name))
                .map(|(_, flag)| *flag)
                .collect();
            let saved = made.clone();
            (made, own.clone(), Some((saved, own, local_plain)))
        };
        if let Ok(mut told) = shorts.lock() {
            told.extend(made.windows.iter().filter_map(Piece::short).map(str::to_owned));
        }
        let cut_plane = plane.filter(|_| cut && bent.is_none());
        let fill_job = (name != "iso" && media.iter().any(|m| m.shows(name))).then(|| {
            let pieces = match bent {
                Some(route) => open::stepped(route, reach, &camera),
                None if iso::is_half(name) => open::half(reach, &camera, iso::half_side(name, side, order_has_half)),
                None => made.windows.clone(),
            };
            let cut = (cut_plane, pieces);
            level::FillJob::new(name, &camera, cut, (&media, bodies), scale)
        });
        let held = plane
            .filter(|_| bent.is_none())
            .map_or(Held::All, Held::Behind);
        let strokes = settled(&made.strokes);
        let sight = (&camera, strokes.as_slice());
        let clip = lines::Clip::build_styled(
            bodies,
            &keep,
            &made.cut,
            (plane, &local_pieces),
            &camera,
            with_extrude_mask,
        )
        .knowing(&made.traces, &made.cut);
        let mut centers = lines::centers_clipped(root, bodies, sight, held, &clip);
        if let Some(job) = &fill_job {
            centers.extend(job.lines(&media, bodies));
        }
        if let Some(route) = route.as_ref().filter(|_| name == "top") {
            centers.push(lines::steps(route, reach, mark));
        }
        if name == "iso" {
            centers.clear();
        }
        let shades = if let Some(p) = &iso_plan {
            let materials: Vec<Option<String>> = bodies
                .iter()
                .map(|body| body_material(root, body))
                .collect();
            iso::shades(bodies, p, &materials, camera, shaded)
        } else {
            Vec::new()
        };
        let whole = plane.or(hcut).filter(|_| bent.is_none()).map(|p| (p, None));
        let planes = whole.into_iter().chain(local).collect();
        let title = if bent.is_some() {
            Some(format!("{mark}-{mark}"))
        } else {
            ((cut && name != "section_top" && (multi_cut || Some(name) != main)) || hcut.is_some())
                .then(|| UNNAMED.to_owned())
        };
        let mut filled = made.cut;
        filled.retain(|(body, _)| {
            bodies.get(*body).is_none_or(|body| {
                !crate::project::hatch::is_gauze_material(root, body)
                    && !iso::no_hatch(root, body)
            })
        });
        if plane.is_none() && bent.is_none() && name != "iso" {
            let soft: Vec<bool> = bodies
                .iter()
                .map(|body| crate::project::hatch::is_gasket_material(root, body))
                .collect();
            filled.extend(skins(bodies, &camera, &made.windows, scale, &soft));
        }
        let view = View {
            name: task.name.clone(),
            camera,
            strokes,
            shades,
            cut: Tone::all(filled),
            centers,
            sizes: Vec::new(),
            title,
            cell: task.cell,
            planes,
            at: None,
            scale: None,
            fold: None,
            tips: made.tips,
            traces: made.traces,
            owners: Vec::new(),
            axes: Vec::new(),
            faced: Vec::new(),
            marks: Vec::new(),
            sketch: None,
            note: None,
        };
        (view, own_used, fresh, fill_job)
    });
    let mut missed = shorts.into_inner().unwrap_or_default();
    missed.sort();
    missed.dedup();
    for name in missed {
        order.notes.push(Note(format!(
            "the window around `{name}` leaves part of a named solid outside its border; name the solids that carry it or give its points"
        )));
    }
    let mut fill_jobs = Vec::new();
    for (task, (view, own_used, fresh, fill_job)) in tasks.into_iter().zip(built) {
        Memo::apply_used(&task.name, &spots, &own_used, &mut used);
        if let Some((saved, own, local_plain)) = fresh {
            memo.record(task.key, &spots, saved, own, local_plain);
        }
        if let Some(job) = fill_job {
            fill_jobs.push(job);
        }
        views.push(view);
    }
    if route.is_some() && !names.iter().any(|name| name == "top") {
        let text = "the steps of cad.section_path show in the view `top`; add it to cad.views";
        order.notes.push(Note(text.to_owned()));
    }
    let rest = iso::leftover_sections(&names, &sections);
    let traces = Camera::named("left").map_or_else(Vec::new, |camera| {
        sections::build(
            order,
            &rest,
            &mut views,
            sections::Context {
                reach,
                shot: Shot {
                    root,
                    bodies,
                    keep: &keep,
                    excluded: &[],
                    plain: &plain,
                    rooms: &[],
                    threads,
                    etches: &etches,
                    helices: &helices,
                    hexes: &hexes,
                    rollings: &rollings,
                    upper: false,
                    level: true,
                    flat: false,
                    camera,
                    hidden: false,
                    bores: false,
                },
                spots: &spots,
                media: &media,
                scale,
                spare,
            },
            (&mut used, &mut fill_jobs),
        )
    });
    for (spot, _) in spots
        .iter()
        .zip(used)
        .filter(|(spot, used)| !used && !spot.path.is_empty())
    {
        if let Some(view) = spot.view.as_ref().filter(|view| !names.contains(view)) {
            order.notes.push(Note(format!(
                "nothing is laid open around `{}`: the view `{view}` is not drawn; add it to cad.views",
                spot.path
            )));
            continue;
        }
        order.notes.push(Note(format!(
            "nothing is laid open around `{}`: no section keeps the piece that holds it whole; write cad = {{ whole = true }} on that piece, or use the view `front`",
            spot.path
        )));
    }
    sections::host(&mut views, traces);
    name_cuts(
        &mut views,
        rest.len() + usize::from(route.is_some()),
        reach,
    );
    iso::sync_traces(&mut views);
    level::once(views.iter_mut().map(|view| &mut view.centers));
    hatch::color_views(order.root, bodies, &mut views, scale);
    (
        views,
        level::FillSet::new(media, bodies, fill_jobs),
    )
}
