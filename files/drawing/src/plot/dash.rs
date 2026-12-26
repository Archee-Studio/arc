use arc_cad::{P2, Step};

use super::way::{Ends, straight};

const LEAST: f64 = 0.2;
const MOST: f64 = 4000.0;

fn cut(points: &[P2], from: f64, to: f64) -> Vec<P2> {
    let mut out = Vec::new();
    let mut at = 0.0;
    for pair in points.windows(2) {
        let [a, b] = *pair else { continue };
        let long = a.to(b);
        let (start, end) = (from.max(at), to.min(at + long));
        if end >= start && long > 0.0 {
            if out.is_empty() {
                out.push(a.mix(b, (start - at) / long));
            }
            out.push(a.mix(b, (end - at) / long));
        }
        at += long;
        if at > to {
            break;
        }
    }
    out
}

pub(super) fn dashed(points: &[P2], pattern: &[f64]) -> Option<Vec<Step>> {
    let whole: f64 = pattern.iter().map(|part| part.abs()).sum();
    let first = *pattern.first()?;
    let long: f64 = points
        .windows(2)
        .map(|pair| match *pair {
            [a, b] => a.to(b),
            _ => 0.0,
        })
        .sum();
    if whole < LEAST || pattern.iter().all(|part| *part >= 0.0) || long / whole > MOST {
        return None;
    }
    let count = (long / whole).floor();
    if count < 1.0 {
        return None;
    }
    let first = first.max(0.0);
    let end = count.mul_add(-whole, long + first) / 2.0;
    let mut out = straight(&cut(points, 0.0, end), Ends::Open);
    let mut at = end - first;
    while at < long {
        let mut own = at;
        for (index, part) in pattern.iter().enumerate() {
            let next = own + part.abs();
            let starts = at < end && index == 0;
            if *part >= 0.0 && !starts && own < long {
                let last = own + whole > long && index == 0;
                let to = if last { long } else { next.min(long) };
                let dot = if *part == 0.0 { 0.01 } else { 0.0 };
                out.extend(straight(&cut(points, own, to + dot), Ends::Open));
            }
            own = next;
        }
        at += whole;
    }
    Some(out)
}

#[cfg(test)]
#[path = "dash.test.rs"]
mod tests;
