use arc_machine::{Even, Node};
use arc_kernel::solid::{Pose, V3};

pub(crate) use crate::ink::flat::{P2, Path2, bounds};
use crate::layout::sheet::View;
use crate::project::view::camera::Camera;
use crate::project::view::lines::Center;

const BEYOND: f64 = 4.0;
const ON: f64 = 0.3;

struct Middle {
    even: Even,
    axis: Option<V3>,
}

fn gather(node: &Node, pose: &Pose, out: &mut Vec<Middle>) {
    for child in &node.nodes {
        let axis = child.cut.then(|| child.poses.first()).flatten();
        out.extend(child.evens.iter().map(|even| Middle {
            even: Even {
                from: pose.apply(even.from),
                to: pose.apply(even.to),
                middle: pose.apply(even.middle),
                host: even.host.moved(pose),
            },
            axis: axis.map(|own| pose.turn(own.x)),
        }));
        if let Some(inner) = child.poses.first() {
            gather(child, &pose.then(inner), out);
        }
    }
}

fn line(even: &Even, camera: &Camera) -> Option<(P2, P2)> {
    let way = even.to - even.from;
    if way.size() < 1e-6 || way.dot(camera.toward).abs() > 1e-6 {
        return None;
    }
    let spots = even.host.corners().map(|p| camera.flat(p));
    let (at, to) = (camera.flat(even.middle), camera.flat(even.middle + way));
    let way = at.way(to).left();
    let reach = spots
        .iter()
        .map(|p| P2::new(p.x - at.x, p.y - at.y).dot(way));
    let low = reach.clone().fold(f64::MAX, f64::min);
    let high = reach.fold(f64::MIN, f64::max);
    Some((at.along(way, low - BEYOND), at.along(way, high + BEYOND)))
}

fn carries(centers: &[Center], a: P2, b: P2) -> bool {
    let way = a.way(b);
    let side = |p: P2| P2::new(p.x - a.x, p.y - a.y).dot(way.left()).abs();
    centers.iter().any(|center| match center {
        Center::Cross(p, _) => side(*p) < ON,
        Center::Path(Path2::Line(p, q)) => side(*p) < ON && side(*q) < ON,
        _ => false,
    })
}

pub(crate) fn middles(root: &Node, views: &mut [View]) {
    let mut found = Vec::new();
    gather(root, &Pose::default(), &mut found);
    for one in found {
        let faces = |view: &View| {
            let toward = view.camera.toward;
            one.axis.is_none_or(|axis| axis.dot(toward).abs() > 0.999)
        };
        let fit =
            |view: &&mut View| view.name != "iso" && bounds(&view.strokes).is_some() && faces(view);
        let mut open = views.iter_mut().filter(fit);
        let drawn = open.find_map(|view| Some((line(&one.even, &view.camera)?, view)));
        if let Some(((a, b), view)) = drawn
            && carries(&view.centers, a, b)
        {
            view.centers.push(Center::Path(Path2::Line(a, b)));
        }
    }
}
