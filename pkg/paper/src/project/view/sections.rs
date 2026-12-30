mod extent;

use std::borrow::Cow;

use arc_kernel::solid::{Body, Box3, Leaf, Pose, Shape, V3};

use crate::ink::flat::{Box2, P2, Stroke};
use crate::layout::order::Order;
use crate::layout::table::block::ratio;
use crate::layout::sheet::{Note, View, letter, settled};
use arc_machine::{Node, Value};
use crate::project::hatch::{self, Tone};
use crate::project::view::camera::Camera;
use crate::project::view::detail::{clipped, found, lost, spot};
use crate::project::view::keep::kept;
use crate::project::view::level;
use crate::project::view::lines::{self, Center, Held};
use crate::project::view::look::{Bench, Shot};
use crate::project::view::open::{self, Made, Piece, Spot, matches_prefix};
use crate::project::view::share::share_lpt;
use crate::project::view::sections::extent::solid;
use crate::project::view::sight::{Glimpse, Plane, Scene, castings, see};

const MORE: f64 = 1.5;
const AXIS_TOL: f64 = 1e-3;
const PAPER_PAD: f64 = 4.0;
const FLAT_TOL: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CutSpec {
    At(f64),
    Of {
        of: String,
        around: Option<String>,
        scale: Option<f64>,
    },
}

pub(crate) struct Context<'a> {
    pub(crate) reach: &'a Box3,
    pub(crate) shot: Shot<'a>,
    pub(crate) spots: &'a [Spot],
    pub(crate) media: &'a [level::Medium],
    pub(crate) scale: f64,
    pub(crate) spare: i32,
}

struct Job {
    index: usize,
    camera: Camera,
    plane: Plane,
    round: bool,
    around: Option<(Box3, String)>,
    scale: Option<f64>,
}

impl Job {
    fn look_at_more(&mut self, bounds: &Box3) {
        let toward = self.camera.toward;
        let deep = |way: V3| {
            let found = bounds.corners().map(|p| way.dot(p - self.plane.at));
            found.into_iter().fold(0.0, f64::max)
        };
        if deep(toward) > MORE * deep(-toward) {
            self.camera = self.camera.turned();
            self.plane.toward = self.camera.toward;
        }
    }
}

struct Built {
    view: View,
    used: Vec<bool>,
    fill: Option<level::FillJob>,
}

pub(crate) struct Mark {
    trace: Center,
    look: Option<V3>,
}

struct TurnAcc {
    axis: Option<(V3, V3)>,
    span: Option<(f64, f64)>,
    non_turn: bool,
    misaligned: bool,
}

fn parse_one(value: &Value) -> Result<CutSpec, String> {
    match value {
        Value::Number(at) if at.base.is_finite() => Ok(CutSpec::At(at.base)),
        Value::Record(_) => {
            let of = value
                .field("of")
                .and_then(Value::text)
                .filter(|text| !text.is_empty())
                .ok_or_else(|| {
                    "cad.sections record requires `of = \"path\"` to a round part".to_owned()
                })?;
            let around = match value.field("around") {
                None => None,
                Some(field) => Some(
                    field
                        .text()
                        .filter(|text| !text.is_empty())
                        .ok_or_else(|| {
                            "cad.sections `around` must be a non-empty path string".to_owned()
                        })?
                        .to_owned(),
                ),
            };
            let scale = match value.field("scale") {
                Some(Value::Number(own)) if own.base.is_finite() && own.base > 0.0 => {
                    Some(own.base)
                }
                _ => None,
            };
            Ok(CutSpec::Of {
                of: of.to_owned(),
                around,
                scale,
            })
        }
        _ => Err(
            "cad.sections expects lengths (e.g. [40 mm]) or records ({ of = \"part\", around = \"group\" })"
                .to_owned(),
        ),
    }
}

pub(crate) fn parse(value: Option<&Value>) -> (Vec<CutSpec>, Vec<String>) {
    let items = match value {
        None => return (Vec::new(), Vec::new()),
        Some(Value::List(items)) => items.as_slice(),
        Some(one) => std::slice::from_ref(one),
    };
    let (mut specs, mut wrong) = (Vec::new(), Vec::new());
    for item in items {
        match parse_one(item) {
            Ok(spec) => specs.push(spec),
            Err(message) => wrong.push(message),
        }
    }
    (specs, wrong)
}

fn collect_turns(node: &Node, pose: Pose, acc: &mut TurnAcc) {
    if node.cut {
        return;
    }
    for piece in node.pieces.iter().filter(|piece| !piece.cut) {
        let Shape::Turn { outline, .. } = &piece.shape else {
            acc.non_turn = true;
            continue;
        };
        let placed = pose.then(&piece.pose);
        let dir = placed.x.unit();
        let (low, high) = outline.bounds();
        let a = placed.apply(V3::X * low.0);
        let b = placed.apply(V3::X * high.0);
        let ref_dir = match acc.axis {
            None => {
                acc.axis = Some((placed.at, dir));
                dir
            }
            Some((_, known)) => {
                if dir.dot(known).abs() < 1.0 - AXIS_TOL {
                    acc.misaligned = true;
                    continue;
                }
                known
            }
        };
        let sa = a.dot(ref_dir);
        let sb = b.dot(ref_dir);
        let (lo, hi) = (sa.min(sb), sa.max(sb));
        acc.span = Some(match acc.span {
            None => (lo, hi),
            Some((cur_lo, cur_hi)) => (cur_lo.min(lo), cur_hi.max(hi)),
        });
    }
    for child in &node.nodes {
        if child.poses.is_empty() {
            collect_turns(child, pose, acc);
        } else {
            for child_pose in &child.poses {
                collect_turns(child, pose.then(child_pose), acc);
            }
        }
    }
}

fn round_plane(root: &Node, path: &str) -> Result<(V3, V3), String> {
    let Some((node, pose)) = found(root, path) else {
        let fix = lost(root, path);
        return Err(format!(
            "cad.sections asks for `{path}`, which is not here; {fix}"
        ));
    };
    let mut acc = TurnAcc {
        axis: None,
        span: None,
        non_turn: false,
        misaligned: false,
    };
    collect_turns(node, pose, &mut acc);
    let (Some((origin, dir)), Some((lo, hi))) = (acc.axis, acc.span) else {
        return Err(format!(
            "cad.sections asks for `{path}`, which is not round"
        ));
    };
    if acc.non_turn || acc.misaligned {
        return Err(format!(
            "cad.sections asks for `{path}`, which is not round"
        ));
    }
    let mid = f64::midpoint(lo, hi);
    let at = origin + dir * (mid - origin.dot(dir));
    Ok((at, dir))
}

fn camera_for(axis: V3, path: &str) -> Result<Camera, String> {
    for name in ["left", "front", "top"] {
        if let Some(camera) = Camera::named(name)
            && camera.toward.dot(axis).abs() > 1.0 - AXIS_TOL
        {
            return Ok(camera);
        }
    }
    Err(format!(
        "cad.sections asks for `{path}`, whose axis is not along X, Y, or Z"
    ))
}

fn rough_scale(order: &Order<'_>, reach: &Box3) -> f64 {
    if let Some(scale) = order.length("scale").filter(|s| s.is_finite() && *s > 0.0) {
        return scale;
    }
    let size = reach.size();
    let span = size.x.max(size.y).max(size.z);
    if span <= 250.0 {
        1.0
    } else if span <= 700.0 {
        0.5
    } else if span <= 1400.0 {
        0.25
    } else {
        0.1
    }
}

fn full_path(root: &Node, path: &str) -> String {
    let bare: Vec<&str> = path
        .split('.')
        .filter_map(|step| step.split('#').next())
        .filter(|step| !step.is_empty())
        .collect();
    if bare.is_empty() {
        String::new()
    } else {
        format!("{}.{}", root.path, bare.join("."))
    }
}

fn box_has(bounds: Box2, p: P2) -> bool {
    p.x >= bounds.low.x && p.x <= bounds.high.x && p.y >= bounds.low.y && p.y <= bounds.high.y
}

fn crop(
    made: Made,
    bodies: &[Body],
    camera: &Camera,
    plane: Plane,
    around: Box3,
    target: String,
    (pad, scale): (f64, f64),
) -> (Made, Option<Piece>) {
    let Some(bounds) = Box2::around(around.corners().map(|p| camera.flat(p))) else {
        return (made, None);
    };
    let padded = Box2 {
        low: bounds.low.shift(-pad, -pad),
        high: bounds.high.shift(pad, pad),
    };
    let corners = vec![
        P2::new(padded.low.x, padded.low.y),
        P2::new(padded.high.x, padded.low.y),
        P2::new(padded.high.x, padded.high.y),
        P2::new(padded.low.x, padded.high.y),
    ];
    let piece = Piece::with_corners(
        Some(plane),
        corners.clone(),
        corners,
        Some(padded),
        *camera,
        Vec::new(),
        target,
    );
    let opened = vec![true; bodies.len()];
    let whole_kept = vec![false; bodies.len()];
    let cropped = open::mend(
        Made::default(),
        &piece,
        (bodies, &opened, &whole_kept),
        (camera, plane),
        &made,
        scale,
    );
    (cropped, Some(piece))
}

struct Near {
    index: Vec<usize>,
    bodies: Vec<Body>,
    keep: Vec<bool>,
    excluded: Vec<bool>,
}

impl Near {
    fn of(shot: &Shot<'_>, bounds: &Box3, plane: Plane) -> Self {
        let cut = |b: &Box3| !plane.clears(b) && !plane.back().clears(b);
        let index: Vec<usize> = shot
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, body)| body.bounds().is_some_and(|b| b.meets(bounds, 0.0) && cut(&b)))
            .map(|(index, _)| index)
            .collect();
        let pick = |flags: &[bool]| {
            index
                .iter()
                .map(|index| flags.get(*index).copied().unwrap_or_default())
                .collect()
        };
        Self {
            bodies: index
                .iter()
                .filter_map(|index| shot.bodies.get(*index).cloned())
                .collect(),
            keep: pick(shot.keep),
            excluded: pick(shot.excluded),
            index,
        }
    }

    fn cut(
        &self,
        shot: Shot<'_>,
        plane: Plane,
        bounds: Box3,
        target: String,
        size: (f64, f64),
    ) -> (Made, Option<Box2>, Option<Piece>) {
        let camera = shot.camera;
        let here = |path: &str| {
            let own = |leaf: &Leaf| matches_prefix(&leaf.path, path);
            self.bodies.iter().any(|body| matches_prefix(path, &body.path) || body.leaves.iter().any(own))
        };
        let threads: Vec<_> = shot.threads.iter().filter(|own| here(&own.path)).cloned().collect();
        let hexes: Vec<_> = shot.hexes.iter().filter(|own| here(&own.path)).cloned().collect();
        let made = Shot {
            bodies: &self.bodies,
            threads: &threads,
            hexes: &hexes,
            keep: &self.keep,
            excluded: &self.excluded,
            helices: &[],
            flat: true,
            ..shot
        }
        .take(Some(plane));
        let (mut made, piece) = crop(made, &self.bodies, &camera, plane, bounds, target, size);
        let faces = made
            .cut
            .iter()
            .flat_map(|(_, loops)| loops.iter().flatten());
        let shown = bounds.corners().map(|p| camera.flat(p));
        let limit = Box2::around(faces.map(|(p, _)| *p).chain(shown));
        for (index, _) in &made.cut {
            if let Some((body, tip)) = self.bodies.get(*index).zip(made.tips.get_mut(*index)) {
                let level = camera.toward * camera.toward.dot(plane.at);
                tip.spots.retain(|p| body.contains(camera.right * p.x + camera.up * p.y + level));
            }
        }
        for (index, _) in &mut made.cut {
            if let Some(whole) = self.index.get(*index) {
                *index = *whole;
            }
        }
        let mut tips = vec![Glimpse::default(); shot.bodies.len()];
        for (tip, whole) in made.tips.into_iter().zip(&self.index) {
            if let Some(slot) = tips.get_mut(*whole) {
                *slot = tip;
            }
        }
        made.tips = tips;
        (made, limit, piece)
    }
}

fn clip_strokes(strokes: Vec<Stroke>, bounds: Box2) -> Vec<Stroke> {
    let has = |p: P2| box_has(bounds, p);
    let mut out = Vec::new();
    for stroke in strokes {
        for path in clipped(&stroke.path, &has) {
            out.push(Stroke {
                ink: stroke.ink,
                path,
            });
        }
    }
    out
}

fn clip_centers(centers: Vec<Center>, bounds: Box2) -> Vec<Center> {
    let has = |p: P2| box_has(bounds, p);
    let mut out = Vec::new();
    for center in centers {
        match center {
            Center::Path(path) => {
                for part in clipped(&path, &has) {
                    out.push(Center::Path(part));
                }
            }
            Center::Hidden(path) => {
                for part in clipped(&path, &has) {
                    out.push(Center::Hidden(part));
                }
            }
            Center::Cross(p, arms) => {
                if has(p) {
                    let [right, up, left, down] = arms;
                    let arms = [
                        right.min(bounds.high.x - p.x),
                        up.min(bounds.high.y - p.y),
                        left.min(p.x - bounds.low.x),
                        down.min(p.y - bounds.low.y),
                    ];
                    out.push(Center::Cross(p, arms));
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn host_rank(name: &str) -> u8 {
    match name {
        "section_top" => 0,
        "top" => 1,
        "section" | "section_front" => 2,
        "front" => 3,
        _ => 4,
    }
}

fn host_index(views: &[View], look: V3) -> Option<usize> {
    views
        .iter()
        .enumerate()
        .filter(|(_, view)| {
            view.camera.toward.dot(look).abs() < FLAT_TOL
                && view.scale.is_none()
                && view.name != "iso"
                && !view.name.starts_with("section ")
        })
        .min_by_key(|(_, view)| host_rank(&view.name))
        .map(|(index, _)| index)
}

fn view(
    job: &Job,
    name: String,
    spare: i32,
    made: Made,
    lines: (Vec<Stroke>, Vec<Center>),
) -> View {
    let mark = letter(job.index);
    View {
        name,
        camera: job.camera,
        strokes: lines.0,
        shades: Vec::new(),
        cut: Tone::all(made.cut),
        centers: lines.1,
        sizes: Vec::new(),
        title: Some(match job.scale {
            Some(own) => format!("{mark}-{mark} ({})", ratio(own)),
            None => format!("{mark}-{mark}"),
        }),
        cell: (0, spare + i32::try_from(job.index).unwrap_or(0)),
        planes: vec![(job.plane, None)],
        at: Some(job.camera.along(job.plane.at)),
        scale: job.scale,
        fold: None,
        tips: if job.round { made.tips } else { Vec::new() },
        traces: made.traces,
        owners: Vec::new(),
        axes: Vec::new(),
        faced: Vec::new(),
        marks: Vec::new(),
        sketch: None,
        note: None,
    }
}

fn laid(job: &Job, name: &str, ctx: &Context<'_>, used: &mut [bool]) -> Made {
    let (plane, camera) = (job.plane, job.camera);
    let shot = Shot { camera, ..ctx.shot };
    let Shot {
        root,
        bodies,
        plain,
        ..
    } = shot;
    let ribs = hatch::ribs(root, bodies, Some(plane));
    let cast = castings(root, bodies);
    let thin = |keep: &[bool]| {
        Made::new(see(&Scene {
            bodies,
            whole: &kept(bodies, keep, Some(plane)),
            ahead: &[],
            camera,
            plane: Some(plane),
            hidden: false,
            bores: false,
            only_cut: true,
            plain,
            rooms: &[],
            ribs: &ribs,
            cast: &cast,
            mend: true,
        }))
    };
    let deep = |keep: &[bool]| Shot { keep, ..shot }.take(Some(plane));
    let take: &dyn Fn(&[bool]) -> Made = if job.round { &deep } else { &thin };
    let bench = Bench {
        name,
        bodies,
        keep: shot.keep,
        spots: ctx.spots,
        camera,
        plane,
    };
    bench.lay(take(shot.keep), used, ctx.scale, take, &|unmask, prefer| {
        shot.take_exterior(unmask, prefer)
    })
}

fn section(job: &Job, ctx: &Context<'_>, pad: f64) -> Built {
    let (plane, camera) = (job.plane, job.camera);
    let shot = Shot { camera, ..ctx.shot };
    let name = format!("section {}", letter(job.index));
    let mut used = vec![false; ctx.spots.len()];
    let (made, bodies, keep, limit, piece) = if let Some((bounds, target)) = &job.around {
        let near = Near::of(&shot, bounds, plane);
        let (made, limit, piece) = near.cut(shot, plane, *bounds, target.clone(), (pad, ctx.scale));
        let Near { bodies, keep, .. } = near;
        (made, Cow::Owned(bodies), Cow::Owned(keep), limit, piece)
    } else {
        let made = laid(job, &name, ctx, &mut used);
        let (bodies, keep) = (Cow::Borrowed(shot.bodies), Cow::Borrowed(shot.keep));
        (made, bodies, keep, None, None)
    };
    let shown = ctx.media.iter().any(|medium| medium.shows(&name));
    let fill = shown.then(|| {
        let cut = (piece.is_none().then_some(plane), piece.into_iter().collect());
        level::FillJob::new(&name, &camera, cut, (ctx.media, ctx.shot.bodies), ctx.scale)
    });
    let strokes = settled(&made.strokes);
    let strokes = match limit {
        Some(limit) => clip_strokes(strokes, limit),
        None => strokes,
    };
    let clip = if limit.is_some() {
        lines::Clip::empty()
    } else {
        lines::Clip::build(&bodies, &keep, &made.cut, (Some(plane), &[]), &camera)
    };
    let held = if job.round {
        Held::Behind(plane)
    } else {
        Held::Through(plane)
    };
    let seen = (&camera, strokes.as_slice());
    let centers = lines::centers_clipped(shot.root, &bodies, seen, held, &clip);
    let mut centers = match limit {
        Some(limit) => clip_centers(centers, limit),
        None => centers,
    };
    if let Some(fill) = &fill {
        centers.extend(fill.lines(ctx.media, ctx.shot.bodies));
    }
    Built {
        view: view(job, name, ctx.spare, made, (strokes, centers)),
        used,
        fill,
    }
}

fn job(root: &Node, spec: &CutSpec, index: usize, reach: &Box3) -> Result<Job, String> {
    let (of, around, scale) = match spec {
        CutSpec::At(x) => {
            let camera =
                Camera::named("left").ok_or_else(|| "there is no view `left`".to_owned())?;
            if *x <= reach.low.x || *x >= reach.high.x {
                return Err(format!(
                    "the section at {x} mm misses the part, which runs from {} to {} mm",
                    reach.low.x, reach.high.x
                ));
            }
            return Ok(Job {
                index,
                camera,
                plane: Plane {
                    at: V3::X * *x,
                    toward: camera.toward,
                },
                round: false,
                around: None,
                scale: None,
            });
        }
        CutSpec::Of { of, around, scale } => (of, around, *scale),
    };
    let (at, axis) = round_plane(root, of)?;
    let camera = camera_for(axis, of)?;
    let around = around.as_ref().map(|path| {
        let bounds = spot(root, path).ok_or_else(|| {
            let fix = lost(root, path);
            format!("cad.sections asks for around `{path}`, which is not here; {fix}")
        })?;
        Ok::<_, String>((bounds, full_path(root, path)))
    });
    Ok(Job {
        index,
        camera,
        plane: Plane {
            at,
            toward: camera.toward,
        },
        round: true,
        around: around.transpose()?,
        scale,
    })
}

pub(crate) fn build(
    order: &mut Order<'_>,
    specs: &[CutSpec],
    views: &mut Vec<View>,
    ctx: Context<'_>,
    (used, fills): (&mut [bool], &mut Vec<level::FillJob>),
) -> Vec<Mark> {
    let mut jobs = Vec::with_capacity(specs.len());
    for (index, spec) in specs.iter().enumerate() {
        match job(order.root, spec, index, ctx.reach) {
            Ok(mut own) => {
                if let Some((bounds, target)) = &mut own.around {
                    *bounds = solid(ctx.shot.bodies, target).unwrap_or(*bounds);
                    let bounds = *bounds;
                    own.look_at_more(&bounds);
                }
                jobs.push(own);
            }
            Err(message) => order.notes.push(Note(message)),
        }
    }
    let pad = PAPER_PAD / rough_scale(order, ctx.reach);
    for built in share_lpt(&jobs, |_| 1, |job| section(job, &ctx, pad)) {
        for (known, own) in used.iter_mut().zip(built.used) {
            *known |= own;
        }
        fills.extend(built.fill);
        views.push(built.view);
    }
    let trace = |job: &Job| {
        let look = -job.camera.toward;
        Mark {
            trace: Center::Trace {
                at: job.plane.at,
                look,
                reach: job.around.as_ref().map_or(*ctx.reach, |(bounds, _)| *bounds),
                mark: letter(job.index),
            },
            look: job.round.then_some(look),
        }
    };
    jobs.iter().map(trace).collect()
}

pub(crate) fn host(views: &mut [View], marks: Vec<Mark>) {
    for Mark { trace, look } in marks {
        let index = match look {
            Some(look) => host_index(views, look),
            None => views.first().filter(|view| view.cell == (0, 0)).map(|_| 0),
        };
        if let Some(view) = index.and_then(|index| views.get_mut(index)) {
            view.centers.push(trace);
        }
    }
}

#[cfg(test)]
mod tests;
