use arc_cad::{Camera, Ink, P2, Path2, Stroke};
use arc_design::Design;
use arc_solid::Body;

use super::fit::near;
use super::{Cover, Judged, Match, Pose, ViewScore, lines, matched, size};
use crate::page::{Form, Page, Seen, ink, path, short, spot};
use crate::ring::far;
use crate::view::Layout;

const MOST: usize = 16;

pub(super) struct Gap {
    pub(super) ink: Ink,
    pub(super) path: Path2,
}

pub(super) struct Bench<'b> {
    pub(super) seen: &'b Seen,
    pub(super) own: Vec<Stroke>,
    pub(super) made: Vec<Stroke>,
    pub(super) axes: Vec<Path2>,
    pub(super) near: f64,
    camera: Camera,
    by: P2,
    bodies: &'b [Body],
    root: &'b str,
}

pub(crate) fn called(camera: Camera) -> String {
    let plain = super::toward(camera.toward);
    let name = ["front", "top", "left", "right", "bottom"]
        .into_iter()
        .find(|name| Camera::named(name).is_some_and(|own| super::same(own, plain)))
        .unwrap_or("back");
    let turn = (0_u32..4).find(|turn| {
        let turn = usize::try_from(*turn).unwrap_or(0);
        super::same(super::rolled(plain, turn), camera)
    });
    match turn {
        Some(0) | None => name.to_owned(),
        Some(turn) => format!("{name} turned {} deg", 90 * turn),
    }
}

impl Bench<'_> {
    fn owners(&self, p: P2) -> Vec<String> {
        let flat = P2::new(p.x - self.by.x, p.y - self.by.y);
        let mut found: Vec<(f64, String)> = Vec::new();
        for leaf in self.bodies.iter().flat_map(|body| &body.leaves) {
            if leaf.path.is_empty() {
                continue;
            }
            let curves = leaf.edges().into_iter();
            let best = curves
                .chain(leaf.silhouettes(self.camera.toward))
                .map(|curve| {
                    let spots: Vec<P2> = curve
                        .stops(0.0, 1.0)
                        .into_iter()
                        .map(|t| self.camera.flat(curve.at(t)))
                        .collect();
                    far(&Path2::Poly(spots), flat)
                })
                .fold(f64::INFINITY, f64::min);
            let name = leaf.path.strip_prefix(self.root).unwrap_or(&leaf.path);
            let name = name.trim_start_matches('.').to_owned();
            match found.iter_mut().find(|(_, known)| *known == name) {
                Some(known) => known.0 = known.0.min(best),
                None => found.push((best, name)),
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let first = found.first().map_or(0.0, |own| own.0);
        found.retain(|own| own.0 < first + self.near && own.0 < 10.0 * self.near);
        found.into_iter().take(2).map(|(_, name)| name).collect()
    }

    pub(super) fn by(&self, gap: &Gap) -> String {
        let names = self.owners(gap.path.at(0.45));
        if names.is_empty() {
            "the part".to_owned()
        } else {
            names.join(" or ")
        }
    }

    fn name(&self, p: P2) -> Option<&str> {
        let things = self.seen.things.iter().filter(|thing| thing.solid());
        let inked = things.filter(|thing| matches!(thing.ink, Ink::Outline | Ink::Hidden));
        inked
            .map(|thing| (thing.far(p), thing.name.as_str()))
            .filter(|(far, _)| *far < self.near)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, name)| name)
    }

    fn sheet(&self, gap: &Gap) -> String {
        let name = self.name(gap.path.at(0.45)).unwrap_or("a line");
        format!("{name}, {} {}", ink(gap.ink), path(&gap.path))
    }

    fn missing(&self) -> (Vec<Gap>, Vec<Gap>) {
        let made = Cover::new(&self.made, self.near);
        let own: Vec<Stroke> = self
            .own
            .iter()
            .filter(|stroke| stroke.ink == Ink::Outline)
            .cloned()
            .collect();
        let seen = Cover::new(&own, self.near);
        let (mut gone, mut other) = (Vec::new(), Vec::new());
        for stroke in &self.own {
            let under = |path: &Path2| {
                stroke.ink == Ink::Hidden
                    && (0..=8).all(|t| seen.on(path.at(f64::from(t) / 8.0)).is_some())
            };
            let gap = |path: Path2| Gap {
                ink: stroke.ink,
                path,
            };
            let missing = made.gaps(&stroke.path, &|ink| ink.is_some());
            gone.extend(missing.into_iter().filter(|path| !under(path)).map(gap));
            let wrong = made.gaps(&stroke.path, &|ink| ink.is_none_or(|ink| ink == stroke.ink));
            let drawn = |path: &Path2| stroke.ink == Ink::Hidden && seen.on(path.at(0.5)).is_some();
            other.extend(wrong.into_iter().filter(|path| !drawn(path)).map(gap));
        }
        self.settled(&mut gone, &self.made);
        (gone, other)
    }

    fn settled(&self, gaps: &mut Vec<Gap>, strokes: &[Stroke]) {
        let wide = Cover::new(strokes, 4.0 * self.near);
        gaps.retain(|gap| {
            gap.path.length() > 10.0 * self.near || wide.on(gap.path.at(0.5)).is_none()
        });
    }

    fn extra(&self) -> Vec<Gap> {
        let own = Cover::new(&self.own, self.near);
        let mut out = Vec::new();
        for stroke in &self.made {
            let found = own.gaps(&stroke.path, &|ink| ink.is_some());
            out.extend(found.into_iter().map(|path| Gap {
                ink: stroke.ink,
                path,
            }));
        }
        self.settled(&mut out, &self.own);
        out
    }

    fn moved(&self, gone: &Gap, made: &Gap) -> Option<(f64, String)> {
        let reach = size(&self.own);
        let reach = 0.4 * reach.x.max(reach.y);
        match (&gone.path, &made.path) {
            (Path2::Line(a, b), Path2::Line(c, d)) => {
                let (way, other) = (a.way(*b), c.way(*d));
                if way.left().dot(other).abs() > 0.02 || gone.ink != made.ink {
                    return None;
                }
                let shift = P2::new(a.x - c.x, a.y - c.y).dot(way.left());
                let t = |p: P2| P2::new(p.x - a.x, p.y - a.y).dot(way);
                let long = a.to(*b);
                let (low, high) = (t(*c).min(t(*d)), t(*c).max(t(*d)));
                let shared = high.min(long) - low.max(0.0);
                if shift.abs() < self.near
                    || shift.abs() > reach
                    || shared < 0.5 * long.max(high - low)
                {
                    return None;
                }
                let text = if way.y.abs() < 1e-6 {
                    format!("y = {} and should be y = {}", short(c.y), short(a.y))
                } else if way.x.abs() < 1e-6 {
                    format!("x = {} and should be x = {}", short(c.x), short(a.x))
                } else {
                    format!(
                        "{} to {} and should be {} to {}",
                        spot(*c),
                        spot(*d),
                        spot(*a),
                        spot(*b)
                    )
                };
                Some((shift.abs(), text))
            }
            (
                Path2::Arc {
                    center: p,
                    radius: r,
                    ..
                },
                Path2::Arc {
                    center: q,
                    radius: s,
                    ..
                },
            ) => {
                let (far, grown) = (p.to(*q), (r - s).abs());
                let alike = gone.path.closed() == made.path.closed();
                let both = far > 0.05 && grown > 0.05;
                let none = far + grown < self.near;
                if !alike || both || none || far > reach || grown > 0.6 * r {
                    return None;
                }
                let text = if far > 0.05 {
                    format!("centre {} and should be {}", spot(*q), spot(*p))
                } else if gone.path.closed() {
                    format!("d = {} and should be {}", short(2.0 * s), short(2.0 * r))
                } else {
                    format!("r = {} and should be {}", short(*s), short(*r))
                };
                Some((far + grown, text))
            }
            _ => None,
        }
    }

    fn paired(&self, gone: &mut Vec<Gap>, extra: &mut Vec<Gap>) -> (Vec<String>, Vec<Path2>) {
        let mut found: Vec<(f64, usize, usize, String)> = Vec::new();
        for (index, one) in gone.iter().enumerate() {
            for (other, two) in extra.iter().enumerate() {
                if let Some((far, text)) = self.moved(one, two) {
                    found.push((far, index, other, text));
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut ones, mut twos, mut out) = (Vec::new(), Vec::new(), Vec::new());
        for (_, index, other, text) in found {
            if ones.contains(&index) || twos.contains(&other) {
                continue;
            }
            let Some((one, two)) = gone.get(index).zip(extra.get(other)) else {
                continue;
            };
            out.push(format!(
                "moved: {} draws its {} {text} ({})",
                self.by(two),
                word(two),
                self.sheet(one)
            ));
            ones.push(index);
            twos.push(other);
        }
        let shifted: Vec<Path2> = ones
            .iter()
            .filter_map(|index| gone.get(*index))
            .chain(twos.iter().filter_map(|index| extra.get(*index)))
            .map(|gap| gap.path.clone())
            .collect();
        let wanted: Vec<Path2> = shifted.iter().take(ones.len()).cloned().collect();
        let mut index = 0;
        gone.retain(|_| {
            index += 1;
            !ones.contains(&(index - 1))
        });
        index = 0;
        extra.retain(|_| {
            index += 1;
            !twos.contains(&(index - 1))
        });
        let tail = |gap: &Gap| {
            [0.0, 1.0].iter().all(|t| {
                let p = gap.path.at(*t);
                shifted.iter().any(|path| far(path, p) < 4.0 * self.near)
            })
        };
        gone.retain(|gap| !tail(gap));
        extra.retain(|gap| !tail(gap));
        (out, wanted)
    }
}

fn word(gap: &Gap) -> String {
    let shape = match &gap.path {
        Path2::Line(..) => "line",
        Path2::Arc { .. } if gap.path.closed() => "circle",
        Path2::Arc { .. } => "arc",
        _ => "curve",
    };
    format!("{} {shape}", ink(gap.ink))
}

struct Tally {
    agrees: bool,
    missing_mm: f64,
    extra_mm: f64,
    wrong_ink_mm: f64,
    moved: usize,
    missing: usize,
    extra: usize,
    size_diffs: usize,
}

fn view(bench: &Bench<'_>, out: &mut Vec<String>) -> Tally {
    let (mut gone, other) = bench.missing();
    let mut extra = bench.extra();
    let (mut rows, mut lost) = bench.shifted(&mut gone, &mut extra);
    let (more, also) = bench.paired(&mut gone, &mut extra);
    rows.extend(more);
    lost.extend(also);
    let moved = rows.len();
    let missing = gone.len();
    let extra_count = extra.len();
    let missing_mm: f64 = gone.iter().map(|gap| gap.path.length()).sum();
    let extra_mm: f64 = extra.iter().map(|gap| gap.path.length()).sum();
    let wrong_ink_mm: f64 = other.iter().map(|gap| gap.path.length()).sum();
    rows.extend(
        gone.iter()
            .map(|gap| format!("missing: {}", bench.sheet(gap))),
    );
    rows.extend(extra.iter().map(|gap| {
        format!(
            "extra: {} draws a {} {}",
            bench.by(gap),
            ink(gap.ink),
            path(&gap.path)
        )
    }));
    rows.extend(other.iter().map(|gap| {
        let turned = if gap.ink == Ink::Hidden {
            "hidden on the sheet but visible on the part: something in front of it is missing"
        } else {
            "visible on the sheet but hidden on the part: something stands in front of it"
        };
        format!("{}: {turned}", bench.sheet(gap))
    }));
    let sizes = bench.seen.things.iter();
    let sizes: Vec<String> = sizes.filter_map(|thing| bench.size(thing, &lost)).collect();
    let size_diffs = sizes.len();
    let (wide, tall) = (size(&bench.own), size(&bench.made));
    if (wide.x - tall.x).abs() > bench.near || (wide.y - tall.y).abs() > bench.near {
        out.push(format!(
            "  overall: the part is {} x {} mm in this view, the sheet {} x {}",
            short(tall.x),
            short(tall.y),
            short(wide.x),
            short(wide.y)
        ));
    }
    let good = rows.is_empty();
    let more = rows.len().saturating_sub(MOST);
    out.extend(rows.into_iter().take(MOST).map(|row| format!("  {row}")));
    if more > 0 {
        out.push(format!("  and {more} more; mend these first"));
    }
    out.extend(sizes.iter().map(|row| format!("  {row}")));
    Tally {
        agrees: good && sizes.is_empty(),
        missing_mm,
        extra_mm,
        wrong_ink_mm,
        moved,
        missing,
        extra: extra_count,
        size_diffs,
    }
}

fn apart(page: &Page, index: usize, found: &Match, pose: Option<&Pose>) -> bool {
    let Some(seen) = page.views.get(index) else {
        return true;
    };
    let sized = seen
        .things
        .iter()
        .any(|thing| matches!(thing.body, Form::Size { .. }));
    let hidden = seen.view.strokes.iter().any(|one| one.ink == Ink::Hidden);
    let others = found.poses.iter().enumerate();
    let better = others
        .filter(|(other, _)| *other != index)
        .filter_map(|(_, pose)| pose.as_ref())
        .any(Pose::known);
    let free = page.real().count() > 1 && better;
    free && !hidden && (!sized || pose.is_none_or(|pose| pose.fit.held < 0.35))
}

#[must_use]
pub fn judge(page: &Page, design: &Design, bodies: &[Body]) -> Judged {
    let found = matched(page, design, bodies);
    let mut out = Vec::new();
    let mut views = Vec::new();
    let (mut good, mut seen_any) = (true, false);
    let (mut score_sum, mut weight_sum) = (0.0, 0.0);
    for (index, seen) in page.real() {
        let pose = found.poses.get(index).and_then(Option::as_ref);
        let Some((pose, camera)) = pose.and_then(|pose| Some((pose, found.camera(pose)?))) else {
            continue;
        };
        let own = lines(seen);
        let detail = found.details.get(index).copied().flatten();
        if let Some(camera) = detail.filter(|_| !pose.known() && page.real().count() > 1) {
            out.push(format!(
                "{} is a detail of the {}: agrees",
                seen.name,
                called(camera)
            ));
            continue;
        }
        if !pose.known() && apart(page, index, &found, Some(pose)) {
            out.push(format!(
                "{} is no straight view of the part, so it was not compared",
                seen.name
            ));
            continue;
        }
        seen_any = true;
        let hidden = own.iter().any(|stroke| stroke.ink == Ink::Hidden);
        let inks: &[Ink] = if hidden {
            &[Ink::Outline, Ink::Hidden]
        } else {
            &[Ink::Outline]
        };
        let bench = Bench {
            seen,
            near: near(&own),
            made: found.drawn(pose, inks),
            axes: super::size::axes(bodies, camera, pose.fit.by),
            own,
            camera,
            by: pose.fit.by,
            bodies,
            root: &design.root.path,
        };
        let mut rows = Vec::new();
        let tally = view(&bench, &mut rows);
        let agrees = tally.agrees;
        good &= agrees;
        let own_len: f64 = bench.own.iter().map(|stroke| stroke.path.length()).sum();
        let made_len: f64 = bench.made.iter().map(|stroke| stroke.path.length()).sum();
        let weight = (own_len + made_len).max(1e-9);
        let view_score = pose.fit.score.clamp(0.0, 1.0);
        score_sum += view_score * weight;
        weight_sum += weight;
        let camera_name = called(camera);
        views.push(ViewScore {
            view: seen.name.clone(),
            camera: camera_name.clone(),
            score: view_score,
            recall: pose.fit.recall.clamp(0.0, 1.0),
            precision: pose.fit.precision.clamp(0.0, 1.0),
            missing_mm: tally.missing_mm,
            extra_mm: tally.extra_mm,
            wrong_ink_mm: tally.wrong_ink_mm,
            moved: tally.moved,
            missing: tally.missing,
            extra: tally.extra,
            size_diffs: tally.size_diffs,
        });
        let cut = found.shots.get(pose.shot).and_then(|shot| shot.cut);
        let cut = if cut.is_some() { " cut open" } else { "" };
        let doubt = if pose.known() {
            ""
        } else {
            " at best, a poor match"
        };
        let state = if agrees { "agrees" } else { "differs" };
        let blind = if hidden || cut == " cut open" {
            ""
        } else {
            " (the sheet shows no hidden lines here, so none were compared)"
        };
        out.push(format!(
            "{} is the {camera_name}{cut}{doubt}: {state}{blind}",
            seen.name
        ));
        out.extend(rows);
    }
    if let Some(layout) = found.layout {
        let name = match layout {
            Layout::First => "first",
            Layout::Third => "third",
        };
        out.push(format!("views stand in {name} angle projection"));
    }
    if !seen_any {
        out.push("no view of this sheet could be compared with the part".to_owned());
    }
    let score = if weight_sum > 0.0 {
        (score_sum / weight_sum).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Judged {
        lines: out,
        pass: good && seen_any,
        score,
        views,
    }
}
