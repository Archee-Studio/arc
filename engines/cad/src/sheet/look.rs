mod cuts;
mod memo;
mod project;
mod shade;

use arc_design::Value;
use arc_solid::{Body, Box3, V3};

use super::axle::{self, Axle};
use super::etch;
use super::fastener;
use super::hatch::Tone;
use super::helix;
use super::lines::Held;
use super::open::{self, Made, Piece, Side, Spot};
use super::order::Order;
use super::rolling;
use super::{Note, Size, View, hatch, letter, level, lines, mate, settled, window};
use crate::camera::Camera;
use crate::keep::kept;
use crate::sight::{Plane, Scene, see};
use crate::thread::Thread;
pub(super) use cuts::Shot;
use cuts::{Bench, UNNAMED, body_material, cover_view, name_cuts, solid, whole};
pub(super) use memo::Memo;
use memo::{Key, Plain, Task};
pub use project::{Pass, project};

pub(super) fn look<'a>(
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
    if lost.is_empty() || order.flag("open") == Some(false) {
        return (views, fills);
    }
    let spots = axle::laid(&views, bodies, &axles, &lost);
    if spots.is_empty() {
        return (views, fills);
    }
    order.notes.truncate(known);
    shown(order, scene, threads, fits, (&spots, memo))
}

fn peeked(
    order: &Order<'_>,
    bodies: &[Body],
    (names, fixed, axles): (&[String], &[bool], &[Axle]),
    mut spots: Vec<Spot>,
) -> Vec<Spot> {
    let views: Vec<(String, Camera)> = names
        .iter()
        .filter(|name| *name != "iso" && *name != "half")
        .filter_map(|name| Some((name.clone(), Camera::named(name)?)))
        .collect();
    window::named(bodies, (fixed, &views, axles), &mut spots);
    if ![order.flag("open"), order.flag("auto")].contains(&Some(false))
        && !spots.iter().any(Spot::polygon)
    {
        let usual = window::usual((order.root, bodies), (fixed, &views, axles), &spots);
        spots.extend(usual);
    }
    spots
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
        !single && (solid(body) || axles.iter().any(|a| a.own == index))
    };
    let keep: Vec<bool> = bodies
        .iter()
        .enumerate()
        .map(|(i, b)| whole(order.root, b).unwrap_or_else(|| bar(i, b)))
        .collect();
    let plain: Vec<String> = order
        .root
        .walk()
        .filter(|n| n.hint("cad", "hatch").and_then(Value::flag) == Some(false))
        .map(|n| n.path.clone())
        .collect();
    let mut rooms = if single || order.hidden().is_some() {
        Vec::new()
    } else {
        crate::keep::rooms(bodies)
    };
    rooms.extend(
        order
            .root
            .walk()
            .skip(1)
            .filter(|n| n.hint("cad", "hidden").and_then(Value::flag) == Some(true))
            .map(|n| n.path.clone()),
    );
    let (etches, wrong) = etch::read(order.root);
    order.notes.extend(wrong.into_iter().map(Note));
    let (helices, wrong) = helix::read(order.root);
    order.notes.extend(wrong.into_iter().map(Note));
    let hexes = fastener::read(order.root);
    let rollings = rolling::read(order.root);
    let side = order.side();
    let shaded = order.flag("shaded").unwrap_or(true);
    let (mut names, sections) = order.views(bodies);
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
        .any(|name| name.starts_with("section") || name == "half");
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
    let mut spare = 2;
    let main = ["front", "section", "half"]
        .into_iter()
        .find(|wanted| names.iter().any(|name| name == wanted))
        .or_else(|| names.first().map(String::as_str));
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
    let level_ink = level::LevelInk::for_standard(crate::standard::resolve(order.root).standard);
    let scale = order
        .length("scale")
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(1.0);
    let mut used = vec![false; spots.len()];
    let mut tasks = Vec::with_capacity(names.len());
    for name in &names {
        let given = order.plate.as_ref().and_then(|plate| plate.camera(name));
        let Some(camera) = given.or_else(|| Camera::named(name)) else {
            continue;
        };
        let cell = match name.as_str() {
            name if Some(name) == main => (0, 0),
            "top" | "section_top" | "edge below" => (1, 0),
            "bottom" => (-1, 0),
            "left" | "edge" => (0, 1),
            "right" => (0, -1),
            _ => {
                spare += 1;
                (0, spare - 1)
            }
        };
        let key = Key {
            name: name.clone(),
            hidden: hidden && name != "iso" && name != "half",
            bores: (bores || !rooms.is_empty()) && name != "iso" && name != "half",
            upper: name == "half" && side == Side::Lower,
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
    let built = crate::share::share_lpt(&tasks, Task::weight, |task| {
        let name = task.name.as_str();
        let camera = task.camera;
        let cut = name.starts_with("section");
        let shot = Shot {
            root,
            bodies,
            keep: &keep,
            excluded: &[],
            plain: &plain,
            rooms: &rooms,
            threads,
            etches: &etches,
            helices: &helices,
            hexes: &hexes,
            rollings: &rollings,
            upper: task.key.upper,
            camera,
            hidden: task.key.hidden,
            bores: task.key.bores,
        };
        let plane = cut.then_some(Plane {
            at: axle::best(axles, camera.toward).0.at,
            toward: camera.toward,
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
                Some((plane, Some(spot.seen(&camera))))
            })
            .collect();
        let bent = route.as_ref().filter(|_| name == "section");
        let (made, own_used, fresh) = if let Some((made, own)) = &task.cached {
            (made.clone(), own.clone(), None)
        } else {
            let mut all = vec![false; spots.len()];
            let mut local_plain = task.plain.clone();
            let made = if let Some(route) = bent {
                shot.part(&open::stepped(route, reach, &camera))
            } else if name == "half" {
                shot.part(&open::half(reach, &camera, side))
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
        let cut_plane = plane.filter(|_| cut && bent.is_none());
        let pieces: Vec<Piece> = if !cut && media.iter().any(|m| m.shows(name)) {
            spots
                .iter()
                .filter(|spot| spot.mode() == open::Mode::Section && spot.shows(name))
                .map(|spot| spot.piece(&camera, 0.0))
                .collect()
        } else {
            Vec::new()
        };
        let fill_job = media.iter().any(|m| m.shows(name)).then(|| level::FillJob {
            view: name.to_owned(),
            camera,
            plane: cut_plane,
            pieces: pieces.clone(),
        });
        let held = plane
            .filter(|_| bent.is_none())
            .map_or(Held::All, Held::Behind);
        let strokes = settled(&made.strokes);
        let sight = (&camera, strokes.as_slice());
        let clip = lines::Clip::build(bodies, &keep, &made.cut, (plane, &local_pieces), &camera);
        let mut centers = lines::centers_clipped(root, bodies, sight, held, &clip);
        if name != "iso" {
            for m in media.iter().filter(|m| m.shows(name)) {
                if !cut {
                    centers.extend(m.lines_in(&camera, bodies, &pieces, None, level_ink));
                } else if bent.is_none()
                    && matches!(m.mode, level::DrawMode::Surface | level::DrawMode::Bath)
                {
                    centers.extend(m.lines_in(&camera, bodies, &[], plane, level_ink));
                }
            }
        }
        if let Some(route) = route.as_ref().filter(|_| name == "top") {
            centers.push(lines::steps(route, reach, mark));
        }
        if name == "iso" {
            centers.clear();
        }
        let shades = if name == "iso" && shaded {
            let materials: Vec<Option<String>> = bodies
                .iter()
                .map(|body| body_material(root, body))
                .collect();
            shade::iso(bodies, &materials, camera)
        } else {
            Vec::new()
        };
        let whole = plane.filter(|_| bent.is_none()).map(|plane| (plane, None));
        let planes = whole.into_iter().chain(local).collect();
        let title = if bent.is_some() {
            Some(format!("{mark}-{mark}"))
        } else {
            (cut && Some(name) != main).then(|| UNNAMED.to_owned())
        };
        let view = View {
            name: task.name.clone(),
            camera,
            strokes,
            shades,
            cut: Tone::all(made.cut),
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
    let section_jobs: Vec<(usize, f64, Camera)> = sections
        .iter()
        .enumerate()
        .filter_map(|(index, &x)| {
            let camera = Camera::named("left")?;
            if x <= reach.low.x || x >= reach.high.x {
                order.notes.push(Note(format!(
                    "the section at {x} mm misses the part, which runs from {} to {} mm",
                    reach.low.x, reach.high.x
                )));
                return None;
            }
            Some((index, x, camera))
        })
        .collect();
    let built_sections = crate::share::share_lpt(
        &section_jobs,
        |_| 1,
        |&(index, x, camera)| {
            let at = V3::X * x;
            let plane = Plane {
                at,
                toward: camera.toward,
            };
            let ribs = hatch::ribs(root, bodies, Some(plane));
            let take = |keep: &[bool]| {
                Made::new(see(&Scene {
                    bodies,
                    whole: &kept(bodies, keep, Some(plane)),
                    camera,
                    plane: Some(plane),
                    hidden: false,
                    bores: false,
                    only_cut: true,
                    plain: &plain,
                    rooms: &[],
                    ribs: &ribs,
                }))
            };
            let mark = letter(index);
            let section_name = format!("section {mark}");
            let bench = Bench {
                name: &section_name,
                bodies,
                keep: &keep,
                spots: &spots,
                camera,
                plane,
            };
            let ext_shot = Shot {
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
                camera,
                hidden: false,
                bores: false,
            };
            let mut local_used = vec![false; spots.len()];
            let made = bench.lay(
                take(&keep),
                &mut local_used,
                scale,
                &take,
                &|unmask, prefer| ext_shot.take_exterior(unmask, prefer),
            );
            let fill_job = media
                .iter()
                .any(|m| m.shows(bench.name))
                .then(|| level::FillJob {
                    view: section_name.clone(),
                    camera,
                    plane: Some(plane),
                    pieces: Vec::new(),
                });
            let strokes = settled(&made.strokes);
            let clip = lines::Clip::build(bodies, &keep, &made.cut, (Some(plane), &[]), &camera);
            let centers = lines::centers_clipped(
                root,
                bodies,
                (&camera, strokes.as_slice()),
                Held::Through(plane),
                &clip,
            );
            let view = View {
                name: section_name,
                camera,
                strokes,
                shades: Vec::new(),
                cut: Tone::all(made.cut),
                centers,
                sizes: Vec::new(),
                title: Some(format!("{mark}-{mark}")),
                cell: (0, spare + i32::try_from(index).unwrap_or(0)),
                planes: vec![(plane, None)],
                at: Some(x),
                scale: None,
                fold: None,
                tips: Vec::new(),
                traces: made.traces,
                owners: Vec::new(),
                axes: Vec::new(),
                faced: Vec::new(),
                marks: Vec::new(),
                sketch: None,
                note: None,
            };
            (view, local_used, fill_job)
        },
    );
    for (view, local_used, fill_job) in built_sections {
        for (dst, src) in used.iter_mut().zip(local_used) {
            *dst |= src;
        }
        if let Some(job) = fill_job {
            fill_jobs.push(job);
        }
        views.push(view);
    }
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
    if let Some(view) = views.first_mut().filter(|view| view.cell == (0, 0)) {
        view.centers.extend(lines::traces(&sections, reach));
    }
    name_cuts(
        &mut views,
        sections.len() + usize::from(route.is_some()),
        reach,
    );
    let cut_ats: Vec<(char, V3)> = views
        .iter()
        .filter_map(|view| {
            let at = view
                .planes
                .iter()
                .find_map(|(plane, around)| around.is_none().then_some(plane.at))?;
            let title = view.title.as_deref()?;
            let (left, right) = title.split_once('-')?;
            let mut chars = left.chars();
            let mark = chars.next()?;
            (left == right && chars.next().is_none()).then_some((mark, at))
        })
        .collect();
    for view in &mut views {
        for center in &mut view.centers {
            if let lines::Center::Trace { at, mark, .. } = center
                && let Some((_, real_at)) = cut_ats.iter().find(|(m, _)| m == mark)
            {
                *at = *real_at;
            }
        }
    }
    hatch::color_views(order.root, bodies, &mut views);
    (
        views,
        level::FillSet::new(media, bodies, level_ink, fill_jobs),
    )
}
