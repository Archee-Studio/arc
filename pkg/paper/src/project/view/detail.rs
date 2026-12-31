mod clip;

use arc_machine::{Node, Value};
use arc_kernel::solid::{Body, Box3, Pose, V3};

pub(crate) use crate::project::view::detail::clip::clipped;
use crate::project::view::detail::clip::{
    Boundary, boundary, circle_stroke, clip_partial, clip_strokes, in_edge,
};
pub(crate) use crate::project::view::detail::clip::{face, flowing, round, sifted};

pub(crate) use crate::ink::flat::{Ink, P2, Path2};
use crate::layout::sheet::View;
use crate::layout::sheet::settled;
use crate::layout::marks::{Size, few, reach};
use crate::project::hatch::{self, Tone};
use crate::project::part::axle;
use crate::project::view::camera::Camera;
use crate::project::view::keep::kept;
use crate::project::view::lines;
use crate::project::view::lines::{Center, Held};
use crate::project::view::open::matches_prefix;
use crate::project::view::sight::{Plane, Scene, castings, see};

struct Wanted {
    at: V3,
    r: f64,
    scale: f64,
}

pub(crate) fn found<'d>(root: &'d Node, path: &str) -> Option<(&'d Node, Pose)> {
    let mut node = root;
    let mut pose = Pose::default();
    for step in path.split('.') {
        let (name, copy) = step.split_once('#').unwrap_or((step, "1"));
        let copy = copy.parse::<usize>().ok()?.checked_sub(1)?;
        node = node.nodes.iter().find(|child| child.name == name)?;
        pose = pose.then(node.poses.get(copy)?);
    }
    Some((node, pose))
}

pub(crate) fn lost(root: &Node, path: &str) -> String {
    let mut node = root;
    for step in path.split('.') {
        let name = step.split('#').next().unwrap_or(step);
        let Some(next) = node.nodes.iter().find(|child| child.name == name) else {
            let known: Vec<String> = node.nodes.iter().map(|child| child.name.clone()).collect();
            let near = arc_machine::nearest(name, known.iter().map(String::as_str));
            return near.map_or_else(
                || format!("`{}` holds {}", node.path, few(&known)),
                |near| format!("did you mean `{near}`?"),
            );
        };
        node = next;
    }
    format!("`{}` is placed {} times", node.path, node.poses.len())
}

pub(crate) fn spot(root: &Node, path: &str) -> Option<Box3> {
    found(root, path).and_then(|(node, pose)| reach(node, &pose))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Middle,
    Edge,
}

fn read(root: &Node, camera: &Camera, value: &Value, focus: Focus) -> Result<Wanted, String> {
    let number = |name: &str| {
        value
            .field(name)
            .and_then(Value::number)
            .map(|q| q.base)
            .filter(|v| v.is_finite() && *v > 0.0)
    };
    let scale = number("scale").unwrap_or(5.0);
    let path = value
        .field("of")
        .and_then(Value::text)
        .ok_or_else(|| "a detail names a solid and a scale".to_owned())?;
    let around = spot(root, path).ok_or_else(|| {
        let fix = lost(root, path);
        format!("a detail is asked of `{path}`, which is not here; {fix}")
    })?;
    let (middle, size) = (around.middle(), around.size());
    let across = camera.right.dot(size).abs();
    let up = camera.up;
    let edge = V3::new(size.x * up.x, size.y * up.y, size.z * up.z)
        .dot(up)
        .abs()
        / 2.0;
    let r = number("r").unwrap_or((across * 1.1).max(2.0));
    let at = if focus == Focus::Middle || edge <= r {
        middle
    } else {
        middle + up * edge
    };
    Ok(Wanted { at, r, scale })
}

fn taken(size: &Size, wanted: &Wanted, center: P2, camera: &Camera) -> Option<Size> {
    let inside = |p: V3| camera.flat(p).to(center) < wanted.r;
    match size {
        Size::Note { at, .. } if inside(*at) => Some(size.clone()),
        Size::Angle { center: at, .. } if inside(*at) => Some(size.clone()),
        Size::Span {
            a,
            b,
            label,
            value,
            cut,
            around,
            base,
        } => {
            let way = (*b - *a).unit();
            let horiz = way.dot(camera.right).abs() > 1.0 - 1e-9;
            let vert = way.dot(camera.up).abs() > 1.0 - 1e-9;
            let make = |a: V3, b: V3, box3: Box3| Size::Span {
                a,
                b,
                around: box3,
                label: label.clone(),
                value: *value,
                cut: *cut,
                base: *base,
            };
            if horiz {
                let close = |p: V3| (camera.flat(p).x - center.x).abs() < wanted.r * 0.9;
                if !close(*a) || !close(*b) {
                    return None;
                }
                let flat = |p: V3| wanted.at + camera.right * camera.right.dot(p - wanted.at);
                let (a, b) = (flat(*a), flat(*b));
                let deep = camera.up * (wanted.r * 0.1);
                Some(make(
                    a,
                    b,
                    Box3 {
                        low: V3::new(a.x.min(b.x), around.low.y, a.z.min(b.z)) - deep,
                        high: V3::new(a.x.max(b.x), around.high.y, a.z.max(b.z)),
                    },
                ))
            } else if vert {
                let close = |p: V3| (camera.flat(p).y - center.y).abs() < wanted.r * 0.9;
                let (fa, fb) = (camera.flat(around.low), camera.flat(around.high));
                let near_x =
                    center.x >= fa.x.min(fb.x) - wanted.r && center.x <= fa.x.max(fb.x) + wanted.r;
                if !near_x || !close(*a) || !close(*b) {
                    return None;
                }
                let flat = |p: V3| wanted.at + camera.up * camera.up.dot(p - wanted.at);
                let (a, b) = (flat(*a), flat(*b));
                let side = camera.right * (wanted.r * 0.1);
                Some(make(
                    a,
                    b,
                    Box3 {
                        low: V3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)) - side,
                        high: V3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)) + side,
                    },
                ))
            } else {
                None
            }
        }
        Size::Round {
            from, to, r, label, ..
        } => {
            let lift = camera.up * *r;
            let level = (*to - *from).unit().dot(camera.right).abs() > 1.0 - 1e-9;
            let held = inside(*from + lift) && inside(*to + lift);
            (level && held).then(|| Size::Note {
                at: from.mix(*to, 0.5) + lift,
                twins: Vec::new(),
                normal: camera.toward,
                label: label.clone(),
            })
        }
        _ => None,
    }
}

fn neat_ratio(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if (rounded - rounded.round()).abs() < 1e-6 {
        format!("{}", rounded.round())
    } else {
        format!("{rounded:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

pub(crate) fn ratio(scale: f64) -> String {
    if scale < 1.0 {
        format!("1:{}", neat_ratio(1.0 / scale))
    } else {
        format!("{}:1", neat_ratio(scale))
    }
}

fn asked(root: &Node) -> &[Value] {
    match root.hint("cad", "details") {
        Some(Value::List(items)) => items.as_slice(),
        Some(one) => std::slice::from_ref(one),
        None => &[],
    }
}

pub(crate) fn partial(root: &Node, bodies: &[Body], views: &mut Vec<View>) -> Vec<String> {
    let mut wrong = Vec::new();
    for value in asked(root) {
        let Some(view_name) = value.field("view").and_then(Value::text) else {
            continue;
        };
        let Some(camera) = Camera::named(view_name) else {
            wrong.push(format!("unknown detail view `{view_name}`"));
            continue;
        };
        let wanted = match read(root, &camera, value, Focus::Middle) {
            Ok(wanted) => wanted,
            Err(message) => {
                wrong.push(message);
                continue;
            }
        };
        let is_cut = value.field("cut").and_then(Value::text) == Some("axis");
        let explicit_r = value
            .field("r")
            .and_then(Value::number)
            .is_some_and(|q| q.base.is_finite() && q.base > 0.0);
        let edge = boundary(value).unwrap_or_else(|message| {
            wrong.push(message);
            Boundary::Wave
        });
        let center = camera.flat(wanted.at);
        let inside = |p: P2| in_edge(p, center, wanted.r, edge);
        let sub_path = value.field("of").and_then(Value::text).unwrap_or("");
        let bare: Vec<&str> = sub_path
            .split('.')
            .filter_map(|step| step.split('#').next())
            .filter(|step| !step.is_empty())
            .collect();
        let full_prefix = if bare.is_empty() {
            String::new()
        } else {
            format!("{}.{}", root.path, bare.join("."))
        };
        let filtered: Vec<Body> = if is_cut && !full_prefix.is_empty() {
            bodies
                .iter()
                .filter(|body| matches_prefix(&body.path, &full_prefix))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let use_sub = is_cut && !filtered.is_empty();
        let active_bodies = if use_sub {
            filtered.as_slice()
        } else {
            bodies
        };
        let plane = is_cut.then(|| {
            let sub_axles = axle::axles(active_bodies);
            let (best, count) = axle::best(&sub_axles, camera.toward);
            let at = if count > 0 {
                best.at
            } else {
                active_bodies
                    .iter()
                    .filter_map(Body::bounds)
                    .reduce(|a, b| a.joined(&b))
                    .map_or(wanted.at, |b| b.middle())
            };
            Plane {
                at,
                toward: camera.toward,
            }
        });
        let base_keep = if use_sub {
            active_bodies
                .iter()
                .map(|body| crate::project::view::look::whole_flag(root, body).unwrap_or(false))
                .collect::<Vec<_>>()
        } else {
            vec![false; active_bodies.len()]
        };
        let whole = kept(active_bodies, &base_keep, plane);
        let ribs = if is_cut {
            hatch::ribs(root, active_bodies, plane)
        } else {
            Vec::new()
        };
        let seen = see(&Scene {
            bodies: active_bodies,
            whole: &whole,
            ahead: &[],
            camera,
            plane,
            hidden: false,
            bores: false,
            only_cut: false,
            plain: &[],
            rooms: &[],
            ribs: &ribs,
            cast: &castings(root, active_bodies),
            mend: true,
        });
        let raw = settled(&seen.strokes);
        let do_clip = !use_sub || explicit_r;
        let strokes = if do_clip {
            clip_partial(&raw, center, wanted.r, edge)
        } else {
            raw
        };
        let cut = if is_cut {
            let raw_cut = seen
                .cut
                .iter()
                .map(|(body, faces)| (*body, crate::project::view::section::loops(faces)))
                .collect();
            let mut toned = Tone::all(raw_cut);
            if do_clip {
                toned = toned
                    .into_iter()
                    .map(|(tone, loops)| {
                        let parts = loops
                            .into_iter()
                            .map(|ring| face(&ring, &round(center, wanted.r)));
                        (tone, parts.filter(|ring| ring.len() > 2).collect())
                    })
                    .collect();
            }
            toned
        } else {
            Vec::new()
        };
        let held = plane.map_or(Held::All, Held::Behind);
        let centers: Vec<Center> =
            lines::centers(root, active_bodies, (&camera, strokes.as_slice()), held)
                .into_iter()
                .filter_map(|c| {
                    if !do_clip {
                        return Some(c);
                    }
                    match c {
                        Center::Thin(a, b) => {
                            let parts = clipped(&Path2::Line(a, b), &inside);
                            parts.into_iter().next().and_then(|path| match path {
                                Path2::Line(u, v) => Some(Center::Thin(u, v)),
                                Path2::Poly(pts) => match pts.as_slice() {
                                    [u, v] => Some(Center::Thin(*u, *v)),
                                    _ => None,
                                },
                                Path2::Arc { .. } | Path2::Ellipse { .. } | Path2::Bend(_) => None,
                            })
                        }
                        Center::Path(p) => {
                            let parts = clipped(&p, &inside);
                            parts.into_iter().next().map(Center::Path)
                        }
                        Center::Hidden(p) => {
                            let parts = clipped(&p, &inside);
                            parts.into_iter().next().map(Center::Hidden)
                        }
                        Center::Cross(at, arms) => inside(at).then(|| {
                            let cap = (wanted.r - at.to(center)).max(2.0) * 0.92;
                            Center::Cross(at, arms.map(|arm| arm.min(cap)))
                        }),
                        Center::Radial(at, hub, arm) => inside(at).then(|| {
                            let cap = (wanted.r - at.to(center)).max(2.0) * 0.92;
                            Center::Radial(at, hub, arm.min(cap))
                        }),
                        Center::Bolt(at, hub, arm) => {
                            inside(at).then_some(Center::Bolt(at, hub, arm))
                        }
                        other => Some(other),
                    }
                })
                .collect();
        let scale = value
            .field("scale")
            .and_then(Value::number)
            .map(|q| q.base)
            .filter(|s| s.is_finite() && *s > 0.0);
        let sheet_scale = root
            .hint("cad", "scale")
            .and_then(Value::number)
            .map(|q| q.base);
        let title = if is_cut {
            let sub_label = found(root, sub_path)
                .map(|(node, _)| crate::layout::table::block::label(node))
                .unwrap_or_else(|| "SECTION".to_owned());
            let suffix = scale
                .filter(|s| sheet_scale.is_none_or(|base| (*s - base).abs() > 1e-6))
                .map(|s| format!(" ({})", ratio(s)))
                .unwrap_or_default();
            Some(format!("{sub_label}{suffix}"))
        } else {
            scale
                .filter(|s| sheet_scale.is_none_or(|base| (*s - base).abs() > 1e-6))
                .map(|s| format!("({})", ratio(s)))
        };
        let cell = views.iter().map(|view| view.cell.1).max().unwrap_or(0) + 1;
        let mut view = View {
            name: format!("partial {view_name}"),
            camera,
            strokes,
            shades: Vec::new(),
            cut,
            centers,
            sizes: Vec::new(),
            title,
            cell: (0, cell),
            planes: plane.into_iter().map(|p| (p, None)).collect(),
            at: None,
            scale,
            fold: None,
            tips: if is_cut { seen.tips } else { Vec::new() },
            traces: if is_cut { seen.traces } else { Vec::new() },
            owners: Vec::new(),
            axes: Vec::new(),
            faced: Vec::new(),
            marks: Vec::new(),
            sketch: None,
            note: None,
        };
        if is_cut {
            let hatch_scale = scale.or(sheet_scale).unwrap_or(1.0);
            hatch::color_views(root, active_bodies, std::slice::from_mut(&mut view), hatch_scale);
        }
        views.push(view);
    }
    wrong
}

pub(crate) fn details(root: &Node, views: &mut Vec<View>, first: usize) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut detail_idx = 0usize;
    for value in asked(root) {
        if value.field("view").is_some() {
            continue;
        }
        let Some(main) = views.first_mut() else {
            break;
        };
        let camera = main.camera;
        let wanted = match read(root, &camera, value, Focus::Edge) {
            Ok(wanted) => wanted,
            Err(message) => {
                wrong.push(message);
                continue;
            }
        };
        let center = camera.flat(wanted.at);
        let mark = crate::layout::sheet::letter(first + detail_idx);
        detail_idx += 1;
        let mut strokes = clip_strokes(&main.strokes, &|p| p.to(center) < wanted.r);
        strokes.push(circle_stroke(Ink::Thin, center, wanted.r));
        let cut = main
            .cut
            .iter()
            .map(|(tone, loops)| {
                let parts = loops
                    .iter()
                    .map(|ring| face(ring, &round(center, wanted.r)));
                (*tone, parts.filter(|ring| ring.len() > 2).collect())
            })
            .collect();
        let mut sizes = Vec::new();
        main.sizes.retain(|size| {
            let moved = taken(size, &wanted, center, &camera);
            let keep = moved.is_none();
            sizes.extend(moved);
            keep
        });
        main.centers.push(Center::Ring {
            at: center,
            r: wanted.r,
            mark,
        });
        let traces = main.traces.clone();
        let cell = views.iter().map(|view| view.cell.1).max().unwrap_or(0) + 1;
        views.push(View {
            name: format!("detail {mark}"),
            camera,
            strokes,
            shades: Vec::new(),
            cut,
            centers: Vec::new(),
            sizes,
            title: Some(format!("{mark} ({})", ratio(wanted.scale))),
            cell: (0, cell),
            planes: Vec::new(),
            at: None,
            scale: Some(wanted.scale),
            fold: None,
            tips: Vec::new(),
            traces,
            owners: Vec::new(),
            axes: Vec::new(),
            faced: Vec::new(),
            marks: Vec::new(),
            sketch: None,
            note: None,
        });
    }
    wrong
}
