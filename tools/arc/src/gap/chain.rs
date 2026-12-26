use std::collections::VecDeque;

use arc_cad::{general_limit, given};
use arc_design::{Design, Node, Value};
use arc_solid::{Body, V3};

use crate::Cause;
use crate::Problem;
use crate::body::face::faces;
use crate::body::seat::size;
use crate::body::twice::{Seat, seats, way};
use crate::gap::unchecked::{Skip, Unchecked, skip};

const LEVEL: f64 = 0.02;
const STEP: f64 = 0.01;
const EVEN: f64 = 1e-6;

struct Play<'d> {
    path: &'d str,
    of: String,
    to: String,
    toward: Option<&'d str>,
    least: f64,
    most: f64,
}

type Stop = (usize, f64);

struct Link {
    body: usize,
    length: f64,
    band: (f64, f64),
}

fn play(node: &Node) -> Option<Play<'_>> {
    let play = node.fact("play")?;
    let path = |name: &str| Some(format!("{}.{}", node.path, play.field(name)?.text()?));
    let length = |name: &str| play.field(name)?.number().map(|size| size.base);
    Some(Play {
        path: &node.path,
        of: path("of")?,
        to: path("to")?,
        toward: play.field("toward").and_then(Value::text),
        least: length("least")?,
        most: length("most")?,
    })
}

fn gap(one: &Body, two: &Body, toward: Option<&str>) -> Option<(V3, f64, f64)> {
    let each = faces(one)
        .into_iter()
        .filter(|face| toward.is_none_or(|name| name == way(face.way)));
    let each = each.flat_map(|face| {
        let way = face.way;
        let at = face.at;
        face.points.into_iter().filter_map(move |spot| {
            if one.contains(spot + way * STEP) || !one.contains(spot - way * STEP) {
                return None;
            }
            let spans = two.spans(spot, way);
            let (from, _) = spans
                .into_iter()
                .find(|(from, _)| *from > -STEP)
                .filter(|(from, _)| *from > LEVEL)?;
            Some((way, at, at + from))
        })
    });
    each.min_by(|a, b| (a.2 - a.1).total_cmp(&(b.2 - b.1)))
}

fn walk(seats: &[Seat], (start, end): (Stop, Stop), way: V3) -> Option<Vec<Stop>> {
    let along = |seat: &&Seat| seat.way.dot(way).abs() > 1.0 - 1e-6;
    let along: Vec<&Seat> = seats.iter().filter(along).collect();
    let mut paths = VecDeque::from([vec![start]]);
    let mut seen: Vec<Stop> = vec![start];
    while let Some(mut path) = paths.pop_front() {
        let now = *path.last()?;
        if now.0 == end.0 {
            path.push(end);
            return Some(path);
        }
        for seat in along.iter().filter(|seat| seat.from == now.0) {
            let next = (seat.to, seat.spot.dot(way));
            let known = |one: &Stop| one.0 == next.0 && (one.1 - next.1).abs() < LEVEL;
            if !seen.iter().any(known) {
                seen.push(next);
                let mut longer = path.clone();
                longer.push(next);
                paths.push_back(longer);
            }
        }
    }
    None
}

fn node<'d>(design: &'d Design, path: &str) -> Option<&'d Node> {
    let path = path.split('#').next()?;
    design.root.walk().find(|node| node.path == path)
}

fn own(node: &Node, length: f64) -> Option<(f64, f64)> {
    let same = node.facts.iter().filter_map(|fact| {
        let size = fact.value.number()?;
        ((size.base - length).abs() < STEP).then_some((fact.name.as_str(), size))
    });
    let mut bands = same.map(|(name, size)| {
        let told = node.hint("cad", "tolerances");
        if let Some(value) = told.and_then(|told| told.field(name)) {
            return given(value, length);
        }
        let fit = size.fit.as_deref()?;
        let (hole, solid) = fit.split_once('/').unwrap_or((fit, fit));
        let class = if node.cut { hole } else { solid };
        given(&Value::Text(class.to_owned()), length)
    });
    let first = bands.next()??;
    bands.all(|band| band == Some(first)).then_some(first)
}

fn band(design: &Design, body: &Body, (length, way): (f64, V3)) -> Option<(f64, f64)> {
    let mut near = body.leaves.iter().filter(|leaf| {
        let ends = leaf.bounds.corners().map(|corner| corner.dot(way));
        let low = ends.iter().copied().fold(f64::INFINITY, f64::min);
        let high = ends.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (high - low - length).abs() < STEP
    });
    let told = near.find_map(|leaf| own(node(design, &leaf.path)?, length));
    if told.is_some() {
        return told;
    }
    let mut path = body.path.split('#').next()?;
    let whole = node(design, path)?
        .hint("cad", "whole")
        .and_then(Value::flag);
    if whole == Some(true) {
        return None;
    }
    loop {
        let class = node(design, path).and_then(|node| node.hint("cad", "general")?.text());
        if let Some(class) = class {
            let class = class.strip_prefix("ISO 2768-")?.chars().next()?;
            return general_limit(class, length).map(|most| (most, -most));
        }
        path = path.rsplit_once('.')?.0;
    }
}

fn judge(
    play: &Play<'_>,
    design: &Design,
    bodies: &[Body],
    seats: &[Seat],
) -> Result<Vec<Problem>, String> {
    let find = |path: &str| {
        let inside = |body: &Body| {
            let own = body.path.split('#').next().unwrap_or("");
            own == path
                || own
                    .strip_prefix(path)
                    .is_some_and(|rest| rest.starts_with('.'))
        };
        let index = bodies.iter().position(inside);
        index.ok_or_else(|| format!("tolerance chain: no solid part is called {path}"))
    };
    let (of, to) = (find(&play.of)?, find(&play.to)?);
    let two = bodies.get(of).zip(bodies.get(to));
    let (way, from, end) = two
        .and_then(|(one, two)| gap(one, two, play.toward))
        .ok_or_else(|| {
            format!(
                "tolerance chain: no flat face of {} looks at {} across a gap",
                play.of, play.to
            )
        })?;
    let stops = walk(seats, ((of, from), (to, end)), way).ok_or_else(|| {
        format!(
            "tolerance chain: no row of touching flat faces leads from {} round to {}",
            play.of, play.to
        )
    })?;
    let mut links: Vec<Link> = Vec::new();
    for pair in stops.windows(2) {
        let [(body, a), (_, b)] = pair else { continue };
        let length = b - a;
        let Some(known) = bodies.get(*body).filter(|_| length.abs() > LEVEL) else {
            continue;
        };
        let (high, low) = band(design, known, (length.abs(), way)).ok_or_else(|| {
            format!(
                "tolerance chain: {} mm of {} has no tolerance; write `cad = {{ tolerances = {{ length = 0.1 mm }} }}` on that solid, or `cad = {{ general = \"ISO 2768-mK\" }}`",
                size(length.abs()),
                known.path
            )
        })?;
        let band = if length > 0.0 {
            (high, low)
        } else {
            (-low, -high)
        };
        links.push(Link {
            body: *body,
            length,
            band,
        });
    }
    let gap = end - from;
    let (high, low) = links.iter().fold((gap, gap), |(high, low), link| {
        (high + link.band.0, low + link.band.1)
    });
    if low >= play.least - EVEN && high <= play.most + EVEN {
        return Ok(Vec::new());
    }
    let half = |link: &Link| (link.band.0 - link.band.1) / 2.0;
    let mean = f64::midpoint(high, low);
    let root = links
        .iter()
        .map(|link| half(link).powi(2))
        .sum::<f64>()
        .sqrt();
    let Some(worst) = links.iter().max_by(|a, b| half(a).total_cmp(&half(b))) else {
        return Ok(Vec::new());
    };
    let name = bodies.get(worst.body).map_or("", |body| body.path.as_str());
    let (file, line) = design.line(play.path).unwrap_or((design.file.as_str(), 1));
    Ok(vec![Problem {
        cause: Cause::Check,
        file: file.to_owned(),
        line,
        at: play.path.to_owned(),
        message: format!(
            "the gap from {} to {} is {} mm as drawn, {} to {} mm at worst and {} to {} mm by root sum square over {} sizes; it must be {} to {} mm",
            play.of,
            play.to,
            size(gap),
            size(low),
            size(high),
            size(mean - root),
            size(mean + root),
            links.len(),
            size(play.least),
            size(play.most)
        ),
        fix: format!(
            "tighten the largest contributor first: {} mm of {name}, {} to {} mm; or change the gap, or put a part that is fitted at assembly in the row",
            size(worst.length.abs()),
            size(worst.band.1),
            size(worst.band.0)
        ),
    }])
}

pub(crate) fn chains(design: &Design, bodies: &[Body]) -> (Vec<Problem>, Vec<Unchecked>) {
    let asked = |node: &&Node| matches!(node.fact("play"), Some(Value::Record(_)));
    let asked: Vec<&Node> = design.root.walk().filter(asked).collect();
    if asked.is_empty() {
        let why = "no gap is declared; in the part that holds both write `play = { of = \"ring\", to = \"lid\", least = 0.1 mm, most = 0.4 mm }`";
        let open = (bodies.len() > 1).then(|| skip(Skip::Judged, "tolerance chains", why));
        return (Vec::new(), open.into_iter().collect());
    }
    let seats = seats(bodies);
    let (mut faults, mut open) = (Vec::new(), Vec::new());
    for node in asked {
        let Some(play) = play(node) else {
            let why = "tolerance chain: `play` needs `of`, `to`, `least` and `most`";
            open.push(skip(Skip::Judged, &node.path, why));
            continue;
        };
        match judge(&play, design, bodies, &seats) {
            Ok(found) => faults.extend(found),
            Err(why) => open.push(skip(Skip::Judged, play.path, &why)),
        }
    }
    (faults, open)
}
