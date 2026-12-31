use std::f64::consts::FRAC_PI_2;

use arc_machine::{Node, Quantity, Value};
use arc_kernel::solid::{Box3, Outline, Shape, V3};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::project::view::lines::Center;
use crate::project::view::lines::rings::{
    Context, END_ON, SIDE_ON, TurnAxis, box_ends, emit_pitch, in_view,
};

const ANGLE_EPS: f64 = 1e-4;
const LEN_EPS: f64 = 0.05;
const BACK_CONE_TOL: f64 = 0.25;
const VIS_PAD: f64 = 1.0;

pub(crate) struct BevelSpec {
    pub(crate) pitch_r: f64,
    pub(crate) cone: f64,
    pub(crate) root_cone: Option<f64>,
    pub(crate) cone_dist: f64,
    pub(crate) face: Option<f64>,
}

fn length_fact(node: &Node, names: &[&str]) -> Option<f64> {
    let dims = Quantity::length(0.0).dims;
    names.iter().find_map(|name| {
        node.fact(name)
            .and_then(Value::number)
            .filter(|q| q.dims == dims && q.base.is_finite() && q.base > LEN_EPS)
            .map(|q| q.base)
    })
}

fn plain_fact(node: &Node, names: &[&str]) -> Option<f64> {
    names.iter().find_map(|name| {
        node.fact(name)
            .and_then(Value::number)
            .filter(|q| q.dims == [0; 5] && q.base.is_finite() && q.base > 0.0)
            .map(|q| q.base)
    })
}

fn angle_fact(node: &Node, names: &[&str]) -> Option<f64> {
    names.iter().find_map(|name| {
        node.fact(name)
            .and_then(Value::number)
            .and_then(Quantity::angle)
            .filter(|rad| rad.is_finite() && *rad > ANGLE_EPS && *rad < FRAC_PI_2 - ANGLE_EPS)
    })
}

pub(crate) fn spec(node: &Node) -> Option<BevelSpec> {
    let pitch_d = length_fact(node, &["pitch_d", "d"]).or_else(|| {
        let module = length_fact(node, &["module", "m"])?;
        let teeth = plain_fact(node, &["teeth", "z"])?;
        Some(module * teeth)
    })?;
    let cone = angle_fact(node, &["cone", "pitch_cone"]).or_else(|| {
        let teeth = plain_fact(node, &["teeth", "z"])?;
        let mate = plain_fact(node, &["mate", "mate_teeth", "z2"])?;
        let rad = (teeth / mate).atan();
        (rad.is_finite() && rad > ANGLE_EPS && rad < FRAC_PI_2 - ANGLE_EPS).then_some(rad)
    })?;
    let pitch_r = 0.5 * pitch_d;
    let cone_dist = length_fact(node, &["cone_distance", "re"])
        .unwrap_or_else(|| pitch_r / cone.sin());
    if !cone_dist.is_finite() || cone_dist <= LEN_EPS {
        return None;
    }
    let root_cone = angle_fact(node, &["root_cone"])
        .filter(|&rf| rf < cone - ANGLE_EPS)
        .or_else(|| {
            let module = length_fact(node, &["module", "m"])?;
            let rf = cone - (1.2 * module / cone_dist).atan();
            (rf.is_finite() && rf > ANGLE_EPS && rf < cone - ANGLE_EPS).then_some(rf)
        });
    let face = length_fact(node, &["face", "width", "face_width"]);
    Some(BevelSpec {
        pitch_r,
        cone,
        root_cone,
        cone_dist,
        face,
    })
}

fn outline_orientation(outline: &Outline, pitch_r: f64, cone: f64) -> Option<(f64, f64)> {
    let (low, high) = outline.bounds();
    if !(low.0.is_finite() && high.0.is_finite() && high.0 > low.0 + LEN_EPS) {
        return None;
    }
    let mut r_lo = 0.0_f64;
    let mut r_hi = 0.0_f64;
    let mut tip_x = high.0;
    let mut tip_r = 0.0_f64;
    let mut tip_idx = 0_usize;
    let end_band = ((high.0 - low.0) * 0.25).max(0.5);
    for (idx, v) in outline.vertices.iter().enumerate() {
        if v.x <= low.0 + end_band {
            r_lo = r_lo.max(v.y);
        }
        if v.x >= high.0 - end_band {
            r_hi = r_hi.max(v.y);
        }
        if v.y > tip_r + 1e-6 {
            tip_r = v.y;
            tip_x = v.x;
            tip_idx = idx;
        }
    }
    let apex_sign = if (r_hi - r_lo).abs() > 1e-3 {
        if r_hi > r_lo { -1.0 } else { 1.0 }
    } else if tip_x >= f64::midpoint(low.0, high.0) {
        -1.0
    } else {
        1.0
    };
    let mut best_x = tip_x;
    let mut best_score = f64::NEG_INFINITY;
    let mut best_idx = tip_idx;
    for (idx, v) in outline.vertices.iter().enumerate() {
        if (v.y - tip_r).abs() <= 0.1 {
            let score = -apex_sign * v.x;
            if score > best_score {
                best_score = score;
                best_x = v.x;
                best_idx = idx;
            }
        }
    }
    let count = outline.vertices.len();
    let has_back_cone = if count >= 3 {
        let prev = outline.vertices.get((best_idx + count - 1) % count);
        let next = outline.vertices.get((best_idx + 1) % count);
        let target_tan = cone.tan();
        [prev, next].into_iter().flatten().any(|nb| {
            let dx = nb.x - best_x;
            let dy = nb.y - tip_r;
            dx.abs() > LEN_EPS
                && dy.abs() > LEN_EPS
                && (apex_sign * dx) < 0.0
                && ((dx.abs() / dy.abs()) - target_tan).abs() <= BACK_CONE_TOL
        })
    } else {
        false
    };
    let heel_x = if has_back_cone {
        best_x - apex_sign * (tip_r - pitch_r) * cone.tan()
    } else {
        best_x
    };
    Some((heel_x, apex_sign))
}

fn heel_from_turn(ctx: &Context<'_>, turn: &TurnAxis, spec: &BevelSpec) -> Option<(V3, V3)> {
    let leaf = ctx.bodies.get(turn.body)?.leaves.get(turn.leaf)?;
    let Shape::Turn { outline, .. } = &leaf.shape else {
        return None;
    };
    let (heel_x, apex_sign) = outline_orientation(outline, spec.pitch_r, spec.cone)?;
    let heel_center = leaf.pose.apply(V3::X * heel_x);
    let toward_apex = leaf.pose.x.unit() * apex_sign;
    Some((heel_center, toward_apex))
}

fn side_visible(strokes: &[Stroke], camera: &crate::project::view::camera::Camera, ends: (V3, V3), r_max: f64) -> bool {
    let a = camera.flat(ends.0);
    let b = camera.flat(ends.1);
    let len = a.to(b);
    if len <= LEN_EPS {
        return false;
    }
    let way = a.way(b);
    let normal = way.left();
    let in_box = |p: P2| {
        let d = P2::new(p.x - a.x, p.y - a.y);
        let t = d.dot(way);
        let n = d.dot(normal).abs();
        t >= -VIS_PAD && t <= len + VIS_PAD && n <= r_max + VIS_PAD
    };
    strokes.iter().any(|stroke| {
        if stroke.ink != Ink::Outline {
            return false;
        }
        match &stroke.path {
            Path2::Line(p, q) => in_box(*p) || in_box(*q),
            Path2::Poly(pts) => pts.iter().any(|p| in_box(*p)),
            Path2::Arc { center, .. } | Path2::Ellipse { center, .. } => in_box(*center),
            Path2::Bend(pts) => pts.iter().any(|(p, _)| in_box(*p)),
        }
    })
}

fn push_clipped(clip: Option<&crate::project::view::lines::Clip>, item: Center, depth: f64, out: &mut Vec<Center>) {
    match clip {
        Some(clip) => clip.push(item, depth, None, out),
        None => out.push(item),
    }
}

pub(crate) struct BevelQuery<'a> {
    pub(crate) node: &'a Node,
    pub(crate) pose: &'a arc_kernel::solid::Pose,
    pub(crate) local: Option<Box3>,
    pub(crate) primary: Option<&'a TurnAxis>,
    pub(crate) explicit: &'a [f64],
}

pub(crate) fn emit(
    query: &BevelQuery<'_>,
    ctx: &Context<'_>,
    seen: &mut Vec<(P2, f64)>,
    out: &mut Vec<Center>,
) {
    let BevelQuery {
        node,
        pose,
        local,
        primary,
        explicit,
    } = *query;
    let Some(spec) = spec(node) else {
        return;
    };
    let axis = primary.map_or_else(|| pose.x.unit(), |turn| turn.axis);
    let dot = axis.dot(ctx.camera.toward).abs();
    let fallback_bounds = local.map(|box3| box3.moved(pose));
    let bounds = primary.map(|turn| turn.bounds).or(fallback_bounds);
    if !bounds.is_none_or(|b| in_view(ctx.held, &b)) {
        return;
    }
    let depth = bounds.map_or_else(
        || ctx.camera.toward.dot(pose.at),
        |b| {
            b.corners()
                .into_iter()
                .map(|p| ctx.camera.toward.dot(p))
                .fold(f64::NEG_INFINITY, f64::max)
        },
    );
    if dot > END_ON {
        let origin = primary.map_or(pose.at, |turn| turn.origin);
        let center = ctx.camera.flat(origin);
        for &r in explicit {
            emit_pitch(ctx, seen, (center, r, depth), out);
        }
        emit_pitch(ctx, seen, (center, spec.pitch_r, depth), out);
        return;
    }
    if dot >= SIDE_ON {
        return;
    }
    let ends = match primary {
        Some(turn) => Some(turn.ends),
        None => fallback_bounds.map(|box3| box_ends(&box3, pose.at, axis)),
    };
    let r_max = primary
        .map_or(spec.pitch_r, |turn| turn.radius.max(spec.pitch_r));
    let unseen = primary.is_some_and(|turn| {
        let own = ctx.clip.zip(ctx.bodies.get(turn.body));
        let drawn = own.and_then(|(clip, body)| clip.drawn_of(turn.body, body));
        drawn.is_some_and(|drawn| drawn.is_empty())
    });
    if unseen {
        return;
    }
    if ctx.bodies.len() > 1
        && let Some(strokes) = ctx.strokes
        && let Some(ends) = ends
        && !side_visible(strokes, ctx.camera, ends, r_max)
    {
        return;
    }
    let (heel_center, toward_apex) = primary
        .and_then(|turn| heel_from_turn(ctx, turn, &spec))
        .or_else(|| ends.map(|(p0, _)| (p0, axis)))
        .unwrap_or((pose.at, axis));
    let apex_dist = spec.pitch_r / spec.cone.tan();
    let apex = heel_center + toward_apex * apex_dist;
    let side = axis.cross(ctx.camera.toward).unit();
    let apex_2d = ctx.camera.flat(apex);
    for sign in [1.0_f64, -1.0_f64] {
        let heel_2d = ctx.camera.flat(heel_center + side * (sign * spec.pitch_r));
        let path = Path2::Poly(vec![heel_2d, apex_2d]);
        push_clipped(ctx.clip, Center::Path(path), depth, out);
    }
    if let Some(root_cone) = spec.root_cone {
        let span = primary.map_or(0.0, |turn| turn.span);
        let raw_face = spec
            .face
            .unwrap_or_else(|| span / spec.cone.cos());
        let face = raw_face.clamp(spec.cone_dist * 0.05, spec.cone_dist * 0.98);
        let inner_re = spec.cone_dist - face;
        let cos_diff = (spec.cone - root_cone).cos();
        if cos_diff > 1e-3 && inner_re > LEN_EPS {
            let heel_axial = spec.cone_dist * root_cone.cos() / cos_diff;
            let heel_r = spec.cone_dist * root_cone.sin() / cos_diff;
            let toe_axial = inner_re * root_cone.cos() / cos_diff;
            let toe_r = inner_re * root_cone.sin() / cos_diff;
            for sign in [1.0_f64, -1.0_f64] {
                let p_heel = apex - toward_apex * heel_axial + side * (sign * heel_r);
                let p_toe = apex - toward_apex * toe_axial + side * (sign * toe_r);
                let seg = Center::Thin(ctx.camera.flat(p_heel), ctx.camera.flat(p_toe));
                push_clipped(ctx.clip, seg, depth, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use arc_machine::{Node, Quantity, Value};
    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, Vertex};

    use crate::project::view::camera::Camera;
    use crate::project::view::lines::rings::{Context, TurnIndex};
    use crate::project::view::lines::{Center, Held, Path2};

    use super::emit;

    fn bevel_blank() -> Shape {
        let cone = 0.5_f64;
        let m = 4.0_f64;
        let r_e = 36.0_f64;
        let b = 20.0_f64;
        let x_toe = b * cone.cos();
        let ha = m;
        let hf = 1.2 * m;
        let tip_heel_x = ha * cone.sin();
        let tip_heel_r = r_e + ha * cone.cos();
        let root_heel_x = -hf * cone.sin();
        let root_heel_r = r_e - hf * cone.cos();
        let tip_toe_r = (tip_heel_r - b * cone.sin()).max(12.0);
        Shape::Turn {
            outline: Outline {
                vertices: vec![
                    Vertex { x: root_heel_x, y: 12.0, bulge: 0.0 },
                    Vertex { x: x_toe, y: 12.0, bulge: 0.0 },
                    Vertex { x: x_toe, y: tip_toe_r, bulge: 0.0 },
                    Vertex { x: tip_heel_x, y: tip_heel_r, bulge: 0.0 },
                    Vertex { x: root_heel_x, y: root_heel_r, bulge: 0.0 },
                ],
            },
            sweep: TAU,
        }
    }

    #[test]
    fn emits_converging_pitch_cone_and_root_cone_lines() -> Result<(), String> {
        let cone = 0.5_f64;
        let r_e = 36.0_f64;
        let re = r_e / cone.sin();
        let root_cone = cone - (4.8_f64 / re).atan();
        let node = Node::told(
            "BevelPinion",
            "gb.bevel".to_owned(),
            vec![
                ("module", Value::Number(Quantity::length(4.0))),
                ("teeth", Value::Number(Quantity::plain(18.0))),
                ("pitch_d", Value::Number(Quantity::length(2.0 * r_e))),
                ("cone", Value::Number(Quantity::turn(cone))),
                ("root_cone", Value::Number(Quantity::turn(root_cone))),
                ("cone_distance", Value::Number(Quantity::length(re))),
                ("face", Value::Number(Quantity::length(20.0))),
                (
                    "cad",
                    Value::Record(vec![("kind".to_owned(), Value::Text("bevel".to_owned()))]),
                ),
            ],
        );
        let body = Body {
            path: "gb.bevel".to_owned(),
            leaves: vec![Leaf::new("gb.bevel", bevel_blank(), Pose::default())],
        };
        let bodies = [body];
        let camera = Camera::named("front").ok_or_else(|| "missing front camera".to_owned())?;
        let ctx = Context {
            arcs: false,
            bodies: &bodies,
            camera: &camera,
            held: Held::All,
            strokes: None,
            clip: None,
            spots: &[],
            turns: TurnIndex::build(&bodies),
        };
        let primary = ctx
            .turns
            .resolve(&node, &Pose::default(), None, None);
        let query = super::BevelQuery {
            node: &node,
            pose: &Pose::default(),
            local: None,
            primary,
            explicit: &[],
        };
        let mut out = Vec::new();
        emit(&query, &ctx, &mut Vec::new(), &mut out);

        let pitch_lines: Vec<(crate::ink::flat::P2, crate::ink::flat::P2)> = out
            .iter()
            .filter_map(|c| match c {
                Center::Path(Path2::Poly(pts)) => match pts.as_slice() {
                    [a, b] => Some((*a, *b)),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        if pitch_lines.len() != 2 {
            return Err(format!("expected 2 pitch cone lines, got {}", pitch_lines.len()));
        }
        let (Some((_, apex_a)), Some((_, apex_b))) = (pitch_lines.first(), pitch_lines.get(1))
        else {
            return Err("missing pitch cone endpoints".to_owned());
        };
        if apex_a.to(*apex_b) > 1e-6 {
            return Err(format!("pitch cone apexes differ: {apex_a:?} vs {apex_b:?}"));
        }
        let expected_apex_x = r_e / cone.tan();
        if (apex_a.x - expected_apex_x).abs() > 0.05 || apex_a.y.abs() > 1e-6 {
            return Err(format!(
                "unexpected apex {apex_a:?}, expected ({expected_apex_x}, 0.0)"
            ));
        }

        let thin_count = out
            .iter()
            .filter(|c| matches!(c, Center::Thin(_, _)))
            .count();
        if thin_count != 2 {
            return Err(format!("expected 2 root cone lines, got {thin_count}"));
        }
        Ok(())
    }
}
