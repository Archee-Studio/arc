use arc_kernel::solid::Body;

use super::{FAR, Loop, Made, P2, Path2, Piece, Stroke, around, clipped};
use crate::ink::merge::within;

const TOUCH: f64 = 0.15;
const LEAST: f64 = 10.0;
const APART: f64 = 5.0;
const HUGS: f64 = 1.5;
const ASIDE: f64 = 0.3;
const PROBES: [f64; 5] = [0.03, 0.27, 0.5, 0.73, 0.97];

fn ends(path: &Path2) -> [P2; 2] {
    [path.at(0.0), path.at(1.0)]
}

fn chains(paths: &[Path2], touch: f64) -> Vec<Vec<usize>> {
    let meets = |a: &Path2, b: &Path2| {
        ends(a).iter().any(|p| within(b, *p, touch)) || ends(b).iter().any(|p| within(a, *p, touch))
    };
    let mut out: Vec<Vec<usize>> = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let near = |chain: &Vec<usize>| chain.iter().filter_map(|own| paths.get(*own)).any(|own| meets(own, path));
        let (mut met, rest): (Vec<_>, Vec<_>) = out.into_iter().partition(near);
        met.push(vec![index]);
        out = rest;
        out.push(met.concat());
    }
    out
}

fn same(a: &Path2, b: &Path2, touch: f64) -> bool {
    PROBES.iter().all(|at| within(b, a.at(*at), touch))
}

struct Room<'a> {
    rims: &'a [Path2],
    inner: &'a dyn Fn(&Path2) -> bool,
    open: &'a dyn Fn(P2) -> bool,
    scale: f64,
}

impl Room<'_> {
    fn loose(&self, paths: &[Path2]) -> Vec<Path2> {
        let touch = TOUCH / self.scale;
        let cut = |p: P2| self.rims.iter().any(|rim| within(rim, p, touch));
        let hugs = |p: P2| self.rims.iter().any(|rim| within(rim, p, HUGS / self.scale));
        let bordered = |path: &Path2| PROBES.iter().filter(|at| cut(path.at(**at))).count() >= 2;
        let own = |path: &&Path2| {
            !PROBES.iter().all(|at| hugs(path.at(*at))) && !bordered(path) && (self.inner)(path)
        };
        let behind: Vec<Path2> = paths.iter().filter(own).cloned().collect();
        let held = |path: &Path2| ends(path).into_iter().filter(|p| cut(*p)).collect::<Vec<P2>>();
        let tails = |path: &Path2| {
            [(0.0, 0.02), (1.0, 0.98)].map(|(at, before)| path.at(at).along(path.at(before).way(path.at(at)), touch))
        };
        let stray = |chain: &Vec<usize>| {
            let own = || chain.iter().filter_map(|index| behind.get(*index));
            let long = own().map(Path2::length).fold(0.0, f64::max);
            let ends: Vec<P2> = own().flat_map(held).collect();
            let spans = ends.iter().any(|a| ends.iter().any(|b| a.to(*b) > APART / self.scale));
            let edged = own().flat_map(tails).any(|p| !(self.open)(p));
            long > LEAST / self.scale && !spans && !edged
        };
        let found = chains(&behind, touch).into_iter().filter(stray).flatten();
        found.filter_map(|index| behind.get(index).cloned()).collect()
    }
}

pub(crate) fn settled(mut made: Made, piece: &Piece, (bodies, cast): (&[Body], &[String]), scale: f64) -> Made {
    let Some(plane) = piece.plane else {
        return made;
    };
    let camera = &piece.camera;
    let open = |p: P2| piece.holds(p);
    let far = camera.toward * (camera.toward.dot(plane.at) - FAR);
    let mut gone: Vec<Path2> = Vec::new();
    for (index, faces) in &made.cut {
        let Some(body) = bodies.get(*index).filter(|body| cast.contains(&body.path)) else {
            continue;
        };
        let metal = |p: P2| {
            let from = camera.right * p.x + camera.up * p.y + far;
            let held = |body: &Body| body.spans(from, camera.toward).iter().any(|span| span.0 < FAR);
            let other = |at: usize| at == *index || !made.cut.iter().any(|(known, _)| *known == at);
            bodies.iter().enumerate().any(|(at, body)| other(at) && held(body))
        };
        let inner = |path: &Path2| {
            let (p, side) = (path.at(0.5), path.at(0.49).way(path.at(0.51)).left());
            [ASIDE, -ASIDE].iter().all(|by| metal(p.along(side, by / scale)))
        };
        let rims: Vec<Path2> = faces.iter().flat_map(|ring: &Loop| around(ring)).collect();
        let own = made.traces.iter().filter(|(name, _)| **name == *body.path);
        let shown: Vec<Path2> = own.flat_map(|(_, path)| clipped(path, &open)).collect();
        let room = Room { rims: &rims, inner: &inner, open: &open, scale };
        gone.extend(room.loose(&shown));
    }
    if gone.is_empty() {
        return made;
    }
    let touch = TOUCH / scale;
    let all_rims: Vec<Path2> = made
        .cut
        .iter()
        .flat_map(|(_, faces)| faces.iter().flat_map(around))
        .collect();
    let on_rim = |path: &Path2| {
        PROBES
            .iter()
            .filter(|at| all_rims.iter().any(|rim| within(rim, path.at(**at), touch)))
            .count()
            >= 2
    };
    let lost = |part: &Path2| !on_rim(part) && gone.iter().any(|own| same(part, own, touch));
    let kept = |path: &Path2| {
        let parts = clipped(path, &open);
        if parts.iter().any(lost) { parts.into_iter().filter(|part| !lost(part)).collect() } else { vec![path.clone()] }
    };
    let strokes = std::mem::take(&mut made.strokes).into_iter();
    made.strokes = strokes
        .flat_map(|stroke| kept(&stroke.path).into_iter().map(move |path| Stroke { ink: stroke.ink, path }))
        .collect();
    let traces = std::mem::take(&mut made.traces).into_iter();
    made.traces = traces
        .flat_map(|(name, path)| kept(&path).into_iter().map(move |path| (name.clone(), path)))
        .collect();
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(paths: &[Path2]) -> usize {
        let rims = [line((0.0, 60.0), (100.0, 60.0)), line((0.0, 0.0), (0.0, 60.0)), line((100.0, 0.0), (100.0, 60.0))];
        let room = Room { rims: &rims, inner: &|_| true, open: &|p| p.y > 0.0, scale: 1.0 };
        room.loose(paths).len()
    }

    fn line(a: (f64, f64), b: (f64, f64)) -> Path2 {
        Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1))
    }

    #[test]
    fn an_edge_of_the_far_wall_that_stops_in_the_open_is_left_out() {
        assert_eq!(left(&[line((40.0, 60.0), (40.0, 20.0))]), 1);
        assert_eq!(left(&[line((30.0, 40.0), (70.0, 40.0)), line((30.0, 40.0), (30.0, 20.0))]), 2);
    }

    #[test]
    fn an_edge_from_cut_to_cut_or_to_the_break_line_stays() {
        assert_eq!(left(&[line((0.0, 30.0), (100.0, 30.0))]), 0);
        assert_eq!(left(&[line((40.0, 60.0), (40.0, 0.0))]), 0);
        assert_eq!(left(&[line((40.0, 60.0), (40.0, 52.0))]), 0);
    }

    #[test]
    fn a_cut_face_border_edge_that_extends_past_the_rim_stays() {
        assert_eq!(left(&[line((0.0, 20.0), (0.0, 80.0))]), 0);
        assert_eq!(left(&[line((0.0, 0.0), (0.0, 60.0))]), 0);
    }
}
