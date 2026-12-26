use std::collections::BTreeMap;

use arc_design::Design;
use arc_syntax::Lines as _;

use super::Order;
use super::Step;
use super::Stuck;
use super::Way;
use super::labels;

const SHOWN: usize = 4;
const AXES: [&str; 3] = ["x", "y", "z"];

fn count(steps: &[Step]) -> usize {
    steps
        .iter()
        .map(|step| step.first.len().max(1) + usize::from(!step.first.is_empty()))
        .sum()
}

fn way(way: Way) -> String {
    let parts = way.0;
    let single = AXES.iter().zip(parts).find(|(_, part)| part.abs() > 0.999);
    match single {
        Some((axis, part)) if part > 0.0 => format!("+{axis}"),
        Some((axis, _)) => format!("-{axis}"),
        None => {
            let [x, y, z] = parts;
            format!("[{x:.2}, {y:.2}, {z:.2}]")
        }
    }
}

fn ways(all: &[Way]) -> String {
    all.iter()
        .map(|one| way(*one))
        .collect::<Vec<_>>()
        .join(", then ")
}

fn copies(paths: &[&str]) -> Vec<String> {
    let mut out: Vec<(&str, usize, &str)> = Vec::new();
    for path in paths {
        let stem = path.split_once('#').map_or(*path, |(stem, _)| stem);
        match out.iter_mut().find(|(known, ..)| *known == stem) {
            Some((_, count, _)) => *count += 1,
            None => out.push((stem, 1, path)),
        }
    }
    out.into_iter()
        .map(|(stem, count, path)| match count {
            1 => path.to_owned(),
            many => format!("{stem} x{many}"),
        })
        .collect()
}

fn listed(names: &[String], labels: &BTreeMap<&str, String>) -> String {
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for path in names {
        let label = labels.get(path.as_str()).map_or("", String::as_str);
        match groups
            .iter_mut()
            .find(|(known, _)| !label.is_empty() && *known == label)
        {
            Some((_, paths)) => paths.push(path),
            None => groups.push((label, vec![path])),
        }
    }
    let shown = groups.into_iter().map(|(label, paths)| {
        let many = paths.len();
        let all = copies(&paths).join(", ");
        match (label, many) {
            ("", _) => all,
            (_, 1) => format!("{all} ({label})"),
            _ => format!("{many} x {label}: {all}"),
        }
    });
    shown.collect::<Vec<_>>().join("; ")
}

fn short(names: &[String]) -> String {
    let more = names.len().saturating_sub(SHOWN);
    let shown: Vec<&str> = names.iter().take(SHOWN).map(String::as_str).collect();
    if more == 0 {
        shown.join(", ")
    } else {
        format!("{} and {more} more", shown.join(", "))
    }
}

fn step(
    (number, one): (&str, &Step),
    labels: &BTreeMap<&str, String>,
    depth: usize,
    out: &mut String,
) {
    let lead = "  ".repeat(depth);
    if !one.first.is_empty() {
        out.line(format_args!(
            "{lead}{number}  put these {} together first",
            one.put.len()
        ));
        for (index, inner) in one.first.iter().enumerate() {
            step(
                (&format!("{number}.{}", index + 1), inner),
                labels,
                depth + 1,
                out,
            );
        }
        out.line(format_args!(
            "{lead}{number}  then move them in as one, along {}",
            ways(&one.along)
        ));
        return;
    }
    let names = listed(&one.put, labels);
    if one.along.is_empty() {
        out.line(format_args!("{lead}{number}  start with {names}"));
    } else {
        out.line(format_args!(
            "{lead}{number}  {names}, along {}",
            ways(&one.along)
        ));
    }
}

fn jam(one: &Stuck, out: &mut String) {
    out.line(format_args!(
        "no way in for {} parts that hold each other: {}",
        one.bodies.len(),
        short(&one.bodies)
    ));
    out.line(format_args!(
        "    nearest: {} would go in along {} if {} left room",
        one.nearest,
        way(Way(one.along.0.map(|part| 0.0 - part))),
        short(&one.stopped_by)
    ));
    out.line(format_args!(
        "    fix: split the part around it, open a side as wide as what must pass, or move the shoulder that stops it; a ring or seal that opens or squeezes to go in says `bends = true`"
    ));
}

pub(crate) fn told(order: &Order) -> String {
    if order.skipped {
        return ", too many bodies to look for an order of assembly".to_owned();
    }
    match order
        .stuck
        .iter()
        .map(|one| one.bodies.len())
        .sum::<usize>()
    {
        0 => format!(", goes together in {} steps", count(&order.steps)),
        many => format!(", no way found to put {many} of them together"),
    }
}

pub(crate) fn show(order: &Order, out: &mut String) {
    for one in &order.stuck {
        jam(one, out);
    }
}

pub(crate) fn whole(design: &Design, order: &Order) -> String {
    let mut out = String::new();
    if order.skipped {
        out.line(format_args!("too many bodies to look for an order; put the parts of one group in a file of their own"));
        return out;
    }
    show(order, &mut out);
    let labels = labels(design);
    out.line(format_args!(
        "each part goes in with a straight move along the axis named, or two one after the other; hands, tools and turning a thread are not checked"
    ));
    for (index, one) in order.steps.iter().enumerate() {
        step((&(index + 1).to_string(), one), &labels, 0, &mut out);
    }
    out
}
