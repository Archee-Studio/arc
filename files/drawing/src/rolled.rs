use std::collections::{BTreeMap, BTreeSet};

use arc_geom::SpatialIndex;
use arc_geom::sheet::{ALL, Item, Sheet};
use arc_syntax::Lines as _;

mod ball;
mod bend;
mod called;
mod face;
mod fit;
mod flat;
mod gather;
mod halved;
mod joined;
mod loose;
mod mate;
mod over;
mod point;
mod roller;
mod seam;
mod settle;
mod stand;
mod teeth;
#[cfg(test)]
#[path = "rolled.test.rs"]
mod tests;
mod turned;
mod twin;
mod views;

pub use arc_geom::sheet::folded;
use ball::balls;
use called::IT;
pub use called::Parts;
use fit::{Frame, Ring};
use flat::{Flat, flat};
use mate::{Axis, Edge};
pub use point::{Numbered, numbered};
use roller::Pair;
use stand::stands;
use teeth::Section;

const TOOTHED: &str = include_str!("../data/toothed.txt");
const ABOUT: &str = include_str!("../data/rolled.txt");
const SHELF: [&str; 2] = ["std/bearing", "std/roller"];
const CLOSE: f64 = 0.02;
const ALIKE: f64 = 0.05;
const SCALES: [(&str, f64); 10] = [
    ("1:2", 2.0),
    ("1:2.5", 2.5),
    ("1:4", 4.0),
    ("1:5", 5.0),
    ("1:10", 10.0),
    ("2:1", 0.5),
    ("2.5:1", 0.4),
    ("4:1", 0.25),
    ("5:1", 0.2),
    ("10:1", 0.1),
];
const NEAREST: f64 = 5.0;
const FARTHEST: f64 = 60.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Rolled {
    pub about: &'static str,
    pub name: Option<String>,
    pub size: [f64; 3],
    pub at: [f64; 2],
    pub area: [f64; 4],
    pub handles: Vec<String>,
    pub over: Vec<String>,
    pub shared: bool,
    pub scaled: Option<(String, &'static str)>,
    frame: Frame,
    ring: Ring,
}

struct Known {
    name: String,
    size: [f64; 3],
}

fn toothed() -> &'static str {
    TOOTHED.lines().next().unwrap_or_default()
}

fn kinds() -> impl Iterator<Item = (&'static str, Vec<&'static str>)> {
    let rows = ABOUT.lines().filter_map(|line| line.split_once(':'));
    rows.map(|(about, kinds)| (about, kinds.split_whitespace().collect()))
}

fn row(line: &str) -> Option<Known> {
    let body = line.trim().strip_prefix("{ name = \"")?;
    let (name, rest) = body.split_once('"')?;
    let size = |key: &str| -> Option<f64> {
        let (_, after) = rest.split_once(&format!(" {key} = "))?;
        after.split_once(" mm")?.0.parse().ok()
    };
    Some(Known {
        name: name.to_owned(),
        size: [size("d")?, size("outside")?, size("width")?],
    })
}

fn table(parts: &[&str]) -> Vec<Known> {
    let mut out: Vec<Known> = Vec::new();
    let mut part = "";
    for line in SHELF
        .iter()
        .filter_map(|path| arc_design::bundled(path))
        .flat_map(str::lines)
    {
        if let Some(name) = line.strip_prefix("part ") {
            part = name.trim_end_matches(" {");
        }
        let Some(found) = parts.contains(&part).then(|| row(line)).flatten() else {
            continue;
        };
        let alike = |own: &&mut Known| own.size.iter().zip(found.size).all(|(a, b)| near(*a, b));
        if let Some(own) = out.iter_mut().find(alike) {
            own.name = format!("{} or {}", own.name, found.name);
        } else {
            out.push(found);
        }
    }
    out
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= CLOSE
}

fn named(known: &[Known], ring: &Ring, by: f64) -> Option<String> {
    let own = ring.size();
    known
        .iter()
        .find(|row| {
            let alike = |(real, drawn): (&f64, f64)| (real / by - drawn).abs() <= ALIKE;
            row.size.iter().zip(own).all(alike)
        })
        .map(|row| row.name.clone())
}

fn scaled(known: &[Known], ring: &Ring) -> Option<(String, &'static str)> {
    let mut hits = SCALES
        .iter()
        .filter_map(|(scale, by)| named(known, ring, *by).map(|name| (name, *scale)));
    let first = hits.next()?;
    hits.next().is_none().then_some(first)
}

fn settled(known: &[Known], rings: &[Ring]) -> Option<(Ring, Option<String>)> {
    let mut listed = rings
        .iter()
        .filter_map(|ring| named(known, ring, 1.0).map(|name| (*ring, Some(name))));
    if let Some(first) = listed.next() {
        return listed.next().is_none().then_some(first);
    }
    let mut plain = rings.iter().filter(|ring| ring.grooved);
    let first = plain.next()?;
    plain.next().is_none().then_some((*first, None))
}

fn owned(
    all: &[Flat],
    frame: &Frame,
    ring: &Ring,
    balls: [usize; 2],
) -> Option<(Vec<usize>, bool)> {
    let [a, b] = balls.map(|ball| all.get(ball).map(|own| (own.top, own.nested)));
    let (a, b) = (a?, b?);
    let block = (a == b && a.1).then_some(a.0);
    if a.1 != b.1 || (a.1 && block.is_none()) {
        return None;
    }
    let mut held: BTreeMap<usize, bool> = BTreeMap::new();
    for own in all {
        let inside = if Some(own.top) == block {
            frame.about(ring, own)
        } else if own.nested {
            false
        } else {
            frame.within(ring, own) || (block.is_none() && frame.outline(ring, own))
        };
        let kept = held.entry(own.top).or_insert(true);
        *kept &= inside;
    }
    let shared = block.is_some_and(|top| held.get(&top) == Some(&false));
    let mut out: Vec<usize> = held
        .into_iter()
        .filter_map(|(top, whole)| (whole || Some(top) == block).then_some(top))
        .collect();
    if let Some(top) = block {
        out.sort_by_key(|own| *own != top);
    }
    Some((out, shared))
}

fn alone(all: &[([usize; 2], Rolled)]) -> Vec<Rolled> {
    let rivals = |balls: &[usize; 2], named: bool| {
        all.iter()
            .filter(|(own, rolled)| {
                own.iter().any(|ball| balls.contains(ball)) && (!named || rolled.name.is_some())
            })
            .count()
    };
    all.iter()
        .filter(|(balls, own)| rivals(balls, own.name.is_some()) == 1)
        .map(|(_, own)| own.clone())
        .collect()
}

struct Search {
    about: &'static str,
    known: Vec<Known>,
    bare: bool,
}

fn handles(items: &[Item], tops: &[usize]) -> Vec<String> {
    let own = tops.iter().filter_map(|top| items.get(*top));
    own.map(|item| item.look.handle.clone()).collect()
}

struct Place<'a> {
    items: &'a [Item],
    all: &'a [Flat],
    straight: &'a [usize],
    index: &'a SpatialIndex,
}

impl Place<'_> {
    fn straight(&self, [x0, y0, x1, y1]: [f64; 4]) -> impl Iterator<Item = &Flat> {
        let close = self.index.query_rect(x0, y0, x1, y1).into_iter();
        close.filter_map(|at| self.all.get(*self.straight.get(at)?))
    }

    fn seen(&self, search: &Search, pair: Pair) -> Option<([usize; 2], Rolled)> {
        let Pair { bases, frame } = pair;
        let walled = |area| self.straight(area).any(|own| frame.walls(own));
        if !frame.flanks().into_iter().all(walled) {
            return None;
        }
        let close: Vec<&Flat> = self.straight(frame.reach()).collect();
        let (ring, name) = settled(&search.known, &frame.rings(&close))?;
        if name.is_none() && !search.bare {
            return None;
        }
        let (tops, shared) = owned(self.all, &frame, &ring, bases)?;
        let (tops, over) = over::parted(self.items, self.all, &tops);
        let unnamed = name.is_none();
        let own = Rolled {
            about: search.about,
            name,
            size: ring.size(),
            at: [frame.at.x, frame.at.y],
            area: frame.area(&ring),
            handles: handles(self.items, &tops),
            over: handles(self.items, &over),
            shared,
            frame,
            ring,
            scaled: unnamed.then(|| scaled(&search.known, &ring)).flatten(),
        };
        Some((bases, own))
    }
}

fn rounds(all: &[Flat]) -> Vec<Pair> {
    let balls = balls(all);
    let mut out = Vec::new();
    for (i, &(first, a, r)) in balls.iter().enumerate() {
        for &(second, b, other) in balls.iter().skip(i + 1) {
            let gap = (b.x - a.x).hypot(b.y - a.y);
            if (r - other).abs() <= r * 0.01 && (r * NEAREST..=r * FARTHEST).contains(&gap) {
                out.push(Pair {
                    bases: [first, second],
                    frame: Frame::between(a, b, r),
                });
            }
        }
    }
    out
}

#[must_use]
pub fn rolled(sheet: &Sheet) -> Vec<Rolled> {
    let items = sheet.model.as_ref().unwrap_or(&sheet.items);
    bearings(items, &flat(sheet, items))
}

fn bearings(items: &[Item], all: &[Flat]) -> Vec<Rolled> {
    let boxes: Vec<[f64; 4]> = all.iter().map(Flat::area).collect();
    let index = SpatialIndex::bulk_load(&boxes);
    let mut out: Vec<([usize; 2], Rolled)> = Vec::new();
    let mut kinds = kinds();
    let balls = kinds.next().map(|(about, kinds)| Search {
        about,
        known: table(&kinds),
        bare: true,
    });
    let rollers = kinds.next().map(|(about, kinds)| Search {
        about,
        known: table(&kinds),
        bare: false,
    });
    let straight: Vec<(usize, [f64; 4])> = all
        .iter()
        .enumerate()
        .filter(|(_, own)| own.ends().is_some())
        .map(|(at, own)| (at, own.area()))
        .collect();
    let (straight, lines): (Vec<usize>, Vec<[f64; 4]>) = straight.into_iter().unzip();
    let place = Place {
        items,
        all,
        straight: &straight,
        index: &SpatialIndex::bulk_load(&lines),
    };
    if let Some(own) = balls {
        let pairs = rounds(all);
        out.extend(pairs.into_iter().filter_map(|pair| place.seen(&own, pair)));
    }
    if let Some(own) = rollers {
        for pair in roller::pairs(all, &index, &own.known) {
            let Some(found) = place.seen(&own, pair) else {
                continue;
            };
            let told = |(_, kept): &([usize; 2], Rolled)| {
                kept.about == found.1.about
                    && kept.handles == found.1.handles
                    && matching(kept.area, found.1.area)
            };
            if !out.iter().any(told) {
                out.push(found);
            }
        }
    }
    alone(&out)
}

fn matching(one: [f64; 4], two: [f64; 4]) -> bool {
    let sides = one.iter().zip(two);
    sides.fold(true, |held, (a, b)| held && near(*a, b))
}

fn bundled(sheet: &Sheet) -> BTreeSet<&str> {
    let named = sheet.bundles.iter().zip(&sheet.labels);
    named
        .filter(|(_, label)| !label.name.is_empty())
        .flat_map(|(bundle, _)| bundle.iter().map(String::as_str))
        .collect()
}

fn called(named: &BTreeSet<&str>, handles: &[String]) -> bool {
    handles.iter().any(|own| named.contains(own.as_str()))
}

fn plain(value: f64) -> f64 {
    let out = (value * 1000.0).round() / 1000.0;
    if out == 0.0 { 0.0 } else { out }
}

fn touching([a0, b0, a1, b1]: [f64; 4], [c0, d0, c1, d1]: [f64; 4]) -> bool {
    let wide = a1.min(c1) - a0.max(c0);
    let high = b1.min(d1) - b0.max(d0);
    let (thin, long) = (wide.min(high), wide.max(high));
    thin.abs() <= ALIKE && long > ALIKE
}

fn besides(own: &Rolled, name: &str) -> String {
    let more = if own.shared {
        ", its block holds other things too"
    } else {
        ""
    };
    format!("{more}{}", over::said(&own.over, name))
}

fn told(out: &mut String, about: &str, found: &[&Rolled], spots: &[[f64; 2]], parts: &Parts) {
    out.line(format_args!(
        "{about}s seen by their shape, {}; bore x outside x width as drawn:",
        found.len()
    ));
    for own in found {
        let [d, outside, width] = own.size.map(plain);
        let [x, y] = own.at.map(plain);
        let name = match (&own.name, &own.scaled) {
            (Some(name), _) => format!("size of {name}"),
            (None, Some((name, scale))) => format!("size of {name} if drawn at {scale}"),
            (None, None) => "size not in the table".to_owned(),
        };
        out.line(format_args!(
            " {}: {d}x{outside}x{width}, {name}, centre {x},{y}{}{}",
            parts.said(&own.handles),
            stands(own.at, spots),
            besides(own, &parts.name(&own.handles))
        ));
    }
}

#[derive(Clone)]
struct Row {
    area: [f64; 4],
    handles: Vec<String>,
    over: Vec<String>,
    wider: Vec<String>,
    open: bool,
    edges: Vec<Edge>,
    axis: Option<Axis>,
}

impl Row {
    fn of(items: &[Item], all: &[Flat], own: &Section) -> Self {
        let (tops, over) = over::parted(items, all, &own.tops);
        Self {
            area: own.area,
            handles: handles(items, &tops),
            over: handles(items, &over),
            wider: handles(items, &own.wider),
            open: own.open,
            edges: own.rims.clone(),
            axis: own.axis,
        }
    }

    fn same(&self, other: &Self) -> bool {
        let sides = self.area.iter().zip(other.area);
        sides.fold(true, |held, (a, b)| held && (a - b).abs() <= ALIKE)
    }

    fn middle(&self) -> [f64; 2] {
        let [x0, y0, x1, y1] = self.area;
        [f64::midpoint(x0, x1), f64::midpoint(y0, y1)]
    }

    fn place(&self) -> String {
        let [x0, y0, x1, y1] = self.area.map(plain);
        format!("x{x0}..{x1} y{y0}..{y1}")
    }

    fn hatched(&self, parts: &Parts) -> String {
        let name = parts.name(&self.handles);
        format!("the hatched part {}{}", self.place(), self.shared(&name))
    }

    fn shared(&self, name: &str) -> String {
        let over = over::said(&self.over, name);
        if self.open {
            return format!(", some of its edges belong to longer lines not listed here{over}");
        }
        if self.wider.is_empty() {
            return over;
        }
        format!(
            ", its hatch {} also fills other parts{over}",
            self.wider.join(" ")
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Want {
    Names,
    Text,
}

struct Told {
    text: String,
    parts: Parts,
}

fn listed(sheet: &Sheet, numbers: &[Numbered], want: Want) -> Told {
    let mut out = String::new();
    let items = sheet.model.as_ref().unwrap_or(&sheet.items);
    let all = flat(sheet, items);
    let cuts = teeth::cuts(items);
    let mut found = bearings(items, &all);
    let named = bundled(sheet);
    found.retain(|own| !called(&named, &own.handles));
    let mut rows = teeth::toothed(&cuts, &all);
    let drawn = loose::loose(&all, &cuts, &rows);
    rows.extend(drawn);
    let mut rows: Vec<Row> = rows.iter().map(|own| Row::of(items, &all, own)).collect();
    rows.retain(|own| !called(&named, &own.handles));
    let seen = point::Seen {
        items,
        all: &all,
        cuts: &cuts,
        found: &found,
        rows: &rows,
        named: &named,
    };
    let aimed = seen.aimed(numbers);
    let sets = found.iter().map(|own| own.handles.as_slice());
    let sets = sets.chain(rows.iter().map(|own| own.handles.as_slice()));
    let notes = found
        .iter()
        .map(|own| (own.handles.clone(), besides(own, IT)));
    let notes = notes.chain(
        rows.iter()
            .chain(aimed.rows())
            .map(|own| (own.handles.clone(), own.shared(IT))),
    );
    let first = |own: &[String]| own.first().map(|own| own.to_uppercase());
    let pointed = aimed.rows().filter_map(|own| {
        Some((
            first(&own.handles)?,
            format!("hatched part {}", own.place()),
        ))
    });
    let whats = found.iter().filter_map(|own| {
        let ([d, outside, width], [x, y]) = (own.size.map(plain), own.at.map(plain));
        let what = format!("{} {d}x{outside}x{width}, centre {x},{y}", own.about);
        Some((first(&own.handles)?, what))
    });
    let whats = whats.chain(rows.iter().filter_map(|own| {
        Some((
            first(&own.handles)?,
            format!("{} {}", toothed(), own.place()),
        ))
    }));
    let parts = Parts::of(sets.chain(aimed.sets()))
        .being(pointed.chain(whats))
        .calling(aimed.called())
        .noting(notes);
    if want == Want::Names {
        return Told { text: out, parts };
    }
    let centres: Vec<[f64; 2]> = found.iter().map(|own| own.at).collect();
    for (about, _) in kinds() {
        let own: Vec<&Rolled> = found.iter().filter(|own| own.about == about).collect();
        if !own.is_empty() {
            told(&mut out, about, &own, &centres, &parts);
        }
    }
    if !rows.is_empty() {
        out.line(format_args!(
            "{}s seen by the teeth on their rim, {} ({}):",
            toothed(),
            rows.len(),
            TOOTHED.lines().nth(1).unwrap_or_default()
        ));
    }
    let spots: Vec<[f64; 2]> = rows.iter().map(Row::middle).collect();
    for own in &rows {
        let mates = found.iter().filter(|mate| touching(own.area, mate.area));
        let mates: Vec<String> = mates
            .map(|own| {
                let [x, y] = own.at.map(plain);
                format!(", touches the {} centred {x},{y}", own.about)
            })
            .collect();
        out.line(format_args!(
            " {}: {}{}{}{}",
            parts.said(&own.handles),
            own.place(),
            stands(own.middle(), &spots),
            mates.concat(),
            own.shared(&parts.name(&own.handles))
        ));
    }
    seen.told(&mut out, &aimed, &parts);
    let known = found.iter().flat_map(|own| &own.handles);
    let known = known.chain(rows.iter().flat_map(|own| &own.handles));
    halved::told(
        &mut out,
        (items, &all, &cuts),
        &known.map(String::as_str).collect(),
    );
    if out.contains(ALL) {
        let mut text = String::new();
        text.line(format_args!(
            "a name such as {ALL}1A2B below stands for every item of that part, its lines, arcs, circles and hatch. It is ready to use: put it in `handles` as it is, with no read before. A change answers with every item it touched; x grows to the right and y grows up the sheet, so of two parts the lower one has the smaller y"
        ));
        out.insert_str(0, &text);
    }
    Told { text: out, parts }
}

#[must_use]
pub fn rolled_text(sheet: &Sheet, numbers: &[Numbered]) -> String {
    listed(sheet, numbers, Want::Text).text
}

#[must_use]
pub fn rolled_parts(sheet: &Sheet, numbers: &[Numbered]) -> Parts {
    listed(sheet, numbers, Want::Names).parts
}
