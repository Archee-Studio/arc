mod draw;
mod fill;
mod parse;

use arc_design::Node;
use arc_solid::{Body, Box3, V3};

use super::clear::Label;
use super::lines::Center;
use super::open::Piece;
use crate::camera::Camera;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::marks::Frame;
use crate::paper::{ARROW, Anchor, Item, Lead, TEXT, Words, wide};
use crate::sight::Plane;

pub(in crate::sheet) use draw::{LevelInk, draw_center};
pub(in crate::sheet) use fill::{FillJob, FillSet};
use fill::{RoomSlab, bodies_in_slab, merged_spans};

const ROW: f64 = 2.0 * TEXT;
const DESCENT: f64 = 0.44 * TEXT;
const ASCENT: f64 = 1.48 * TEXT;
const GAP: f64 = 0.8;
#[cfg(test)]
const ROWS: f64 = 16.0;
const FINE: u32 = 240;
const SLIDES: u32 = 80;
const RISES: u32 = 8;
const STEP: f64 = 3.0;
const OUT: f64 = 5.0;
#[cfg(test)]
const SHELF_PAD: f64 = 8.0;
#[cfg(test)]
const SPAN_GAP: f64 = 2.0;
const LEADER_COST: f64 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sheet) enum MediumKind {
    Liquid,
    Oil,
    Water,
    Coolant,
    Fuel,
    Gas,
    Granular,
    Soil,
    Concrete,
    SolidFill,
}

impl MediumKind {
    pub(super) fn parse(text: &str) -> Option<Self> {
        match text {
            "liquid" => Some(Self::Liquid),
            "oil" => Some(Self::Oil),
            "water" => Some(Self::Water),
            "coolant" => Some(Self::Coolant),
            "fuel" => Some(Self::Fuel),
            "gas" => Some(Self::Gas),
            "granular" => Some(Self::Granular),
            "soil" => Some(Self::Soil),
            "concrete" => Some(Self::Concrete),
            "solid_fill" | "solid fill" => Some(Self::SolidFill),
            _ => None,
        }
    }

    pub(super) const fn noun(self) -> &'static str {
        match self {
            Self::Liquid => "liquid",
            Self::Oil => "oil",
            Self::Water => "water",
            Self::Coolant => "coolant",
            Self::Fuel => "fuel",
            Self::Gas => "gas",
            Self::Granular => "granular",
            Self::Soil => "soil",
            Self::Concrete => "concrete",
            Self::SolidFill => "solid fill",
        }
    }

    pub(super) const fn default_mode(self) -> DrawMode {
        match self {
            Self::Oil => DrawMode::Bath,
            Self::Water | Self::Coolant | Self::Fuel | Self::Liquid => DrawMode::Surface,
            Self::Gas | Self::Granular | Self::Soil | Self::Concrete | Self::SolidFill => {
                DrawMode::Fill
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sheet) enum DrawMode {
    Bath,
    Surface,
    Fill,
}

impl DrawMode {
    pub(super) fn parse(text: &str) -> Option<Self> {
        match text {
            "bath" => Some(Self::Bath),
            "surface" => Some(Self::Surface),
            "fill" => Some(Self::Fill),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(super) struct Medium {
    pub(super) of: String,
    pub(super) room: Box3,
    pub(super) kind: MediumKind,
    pub(super) mode: DrawMode,
    pub(super) up: V3,
    pub(super) high: f64,
    pub(super) words: Vec<(f64, String, bool)>,
    pub(super) views: Option<Vec<String>>,
}

pub(super) fn read(root: &Node) -> Result<Vec<Medium>, String> {
    parse::read(root)
}

pub(super) fn axis_span(room: Box3, axis: V3) -> (f64, f64) {
    let mid = room.middle().dot(axis);
    let half = room.size() * 0.5;
    let ext = half.x * axis.x.abs() + half.y * axis.y.abs() + half.z * axis.z.abs();
    (mid - ext, mid + ext)
}

fn halves(text: &str) -> Vec<&str> {
    let cuts = text.match_indices(' ').map(|(at, _)| text.split_at(at));
    let long = |(a, b): &(&str, &str)| wide(a, TEXT).max(wide(b.trim_start(), TEXT));
    cuts.min_by(|a, b| long(a).total_cmp(&long(b)))
        .map_or_else(Vec::new, |(a, b)| vec![a, b.trim_start()])
}

pub(super) fn label(center: &Center, frame: &Frame, around: Box2) -> Option<Label> {
    let Center::Level {
        from,
        to,
        text,
        above,
        ..
    } = center
    else {
        return None;
    };
    if text.is_empty() {
        return None;
    }
    let path = frame.path(&Path2::Line(*from, *to));
    let (a, b) = (path.at(0.0), path.at(1.0));
    let words = |at: P2, text: &str, anchor: Anchor| {
        Item::Words(Words {
            at,
            text: text.to_owned(),
            height: TEXT,
            turn: 0.0,
            anchor,
            ink: Ink::Text,
        })
    };
    let mut choices = Vec::new();
    let whole = [text.as_str()];
    let mid = a.mix(b, 0.5);
    let seg_lo = a.x.min(b.x).max(around.low.x + 1.0);
    let seg_hi = a.x.max(b.x).min(around.high.x - 1.0);
    let scopes = [
        (seg_lo, seg_hi, 0.0),
        (around.low.x + 1.0, around.high.x - 1.0, 20.0),
    ];
    let split = halves(text);
    for (lo_bound, hi_bound, scope_cost) in scopes {
        for (rows, late) in [(&whole[..], 0.0), (split.as_slice(), 12.0)] {
            if rows.is_empty() {
                continue;
            }
            let half = rows.iter().map(|row| wide(row, TEXT)).fold(0.0, f64::max) / 2.0;
            let room = (hi_bound - lo_bound).max(0.0) / 2.0 - half;
            if room < 0.0 {
                continue;
            }
            let last = rows.iter().skip(1).fold(0.0, |sum, _| sum + ROW);
            let base_x = mid.x.clamp(lo_bound + half, hi_bound - half);
            for step in 0..=SLIDES {
                let by = f64::from(step) * STEP;
                if by > room {
                    break;
                }
                let sides = [(GAP + DESCENT + last, *above), (-(GAP + ASCENT), !*above)];
                for (up, usual) in sides {
                    for by in [-by, by] {
                        let cx = base_x + by;
                        if cx - half < lo_bound - 1e-6 || cx + half > hi_bound + 1e-6 {
                            continue;
                        }
                        let top = P2::new(cx, mid.y + up);
                        let downs = std::iter::successors(Some(0.0), |down| Some(down + ROW));
                        let rows = rows.iter().zip(downs);
                        let rows = rows
                            .map(|(row, down)| words(top.shift(0.0, -down), row, Anchor::Middle));
                        let far = scope_cost
                            + late
                            + (cx - mid.x).abs() / 20.0
                            + if usual { 0.0 } else { 8.0 };
                        choices.push((far, rows.collect()));
                    }
                }
            }
        }
    }
    for step in 0..=RISES {
        for rise in [STEP, -STEP].map(|by| by * f64::from(step)) {
            let sides = [
                (b, around.high.x + OUT, Anchor::Left, 1.0),
                (a, around.low.x - OUT, Anchor::Right, -1.0),
            ];
            for (tip, x, anchor, way) in sides {
                let knee = P2::new(x, tip.y + rise);
                let end = knee.shift(way * wide(text, TEXT), 0.0);
                let lead = Item::Lead(Lead {
                    points: vec![tip, knee, end],
                    dot: true,
                    arrow: ARROW,
                });
                let reach = (knee.x - tip.x).abs();
                let far = LEADER_COST + rise.abs() + reach / 10.0;
                choices.push((
                    far,
                    vec![lead, words(knee.shift(0.0, GAP + DESCENT), text, anchor)],
                ));
            }
        }
    }
    Some(Label::new(choices))
}

#[cfg(test)]
fn extend_span(
    (lo, hi): (f64, f64),
    anchor: (f64, f64),
    others: &[(f64, f64)],
    (from, to): (f64, f64),
    shelf: f64,
) -> (f64, f64) {
    let left_room = (lo - from).max(0.0);
    let right_room = (to - hi).max(0.0);
    if left_room >= right_room {
        let limit = others
            .iter()
            .filter(|(_, ohi)| *ohi <= lo)
            .map(|(_, ohi)| *ohi + SPAN_GAP)
            .fold(from, f64::max);
        ((anchor.0.min(lo) - shelf).max(limit).min(lo), hi)
    } else {
        let limit = others
            .iter()
            .filter(|(olo, _)| *olo >= hi)
            .map(|(olo, _)| *olo - SPAN_GAP)
            .fold(to, f64::min);
        (lo, (anchor.1.max(hi) + shelf).min(limit).max(hi))
    }
}

impl Medium {
    pub(super) fn shows(&self, name: &str) -> bool {
        self.views
            .as_ref()
            .is_none_or(|views| views.iter().any(|view| view == name))
    }

    pub(super) fn noun(&self) -> &'static str {
        self.kind.noun()
    }

    pub(super) fn said(&self) -> Vec<(&str, f64)> {
        self.words
            .iter()
            .map(|(at, text, _)| (text.as_str(), *at))
            .collect()
    }

    pub(super) fn across(&self, camera: &Camera) -> Option<(f64, f64)> {
        if camera.up.dot(self.up) < 1.0 - 1e-9 {
            return None;
        }
        Some(axis_span(self.room, camera.right))
    }

    #[cfg(test)]
    fn cutaway_spans(
        &self,
        y: f64,
        from: f64,
        to: f64,
        camera: &Camera,
        pieces: &[Piece],
    ) -> Vec<(f64, f64)> {
        let slab = RoomSlab::of(self.room, self.up);
        let inside = |p: P2| {
            pieces.iter().any(|piece| {
                let Some(plane) = piece.plane else {
                    return false;
                };
                let depth = camera.toward.dot(plane.at);
                let at = camera.right * p.x + camera.up * p.y + camera.toward * (depth - 0.01);
                piece.holds(p) && slab.holds(at)
            })
        };
        merged_spans(P2::new(from, y), P2::new(to, y), &inside)
    }

    #[cfg(test)]
    fn band_anchor(
        &self,
        y: f64,
        span: (f64, f64),
        bounds: (f64, f64),
        dir: f64,
        camera: &Camera,
        pieces: &[Piece],
    ) -> (f64, f64) {
        let (floor, ceil) = axis_span(self.room, self.up);
        let (mut lo, mut hi) = span;
        for step in [2.0 * ROW, 4.0 * ROW] {
            let sample_y = (y + dir * step).clamp(floor + 0.1, ceil - 0.1);
            for (slo, shi) in self.cutaway_spans(sample_y, bounds.0, bounds.1, camera, pieces) {
                if shi >= span.0 && slo <= span.1 {
                    lo = lo.min(slo);
                    hi = hi.max(shi);
                }
            }
        }
        (lo, hi)
    }

    #[cfg(test)]
    fn exposes_fluid(&self, from: f64, to: f64, camera: &Camera, pieces: &[Piece]) -> bool {
        let (floor, _) = axis_span(self.room, self.up);
        let depth_span = (self.high - floor).max(1.0);
        let step = depth_span / ROWS;
        let mut y = self.high - step * 0.75;
        while y > floor {
            if !self.cutaway_spans(y, from, to, camera, pieces).is_empty() {
                return true;
            }
            y -= step;
        }
        false
    }

    #[cfg(test)]
    pub(super) fn lines(&self, camera: &Camera, pieces: &[Piece]) -> Vec<Center> {
        let Some((from, to)) = self.across(camera) else {
            return Vec::new();
        };
        let mode = self.mode;
        let full = || {
            self.words
                .iter()
                .map(|(y, text, above)| Center::Level {
                    from: P2::new(from, *y),
                    to: P2::new(to, *y),
                    text: text.clone(),
                    above: *above,
                    mode,
                    style: LevelInk::Thin,
                })
                .collect()
        };
        if pieces.is_empty() {
            return full();
        }
        let spans_by_word: Vec<Vec<(f64, f64)>> = self
            .words
            .iter()
            .map(|(y, _, _)| self.cutaway_spans(*y, from, to, camera, pieces))
            .collect();
        if spans_by_word.iter().all(Vec::is_empty) {
            if self.exposes_fluid(from, to, camera, pieces) {
                return Vec::new();
            }
            return full();
        }
        let mut out = Vec::new();
        for ((y, text, above), spans) in self.words.iter().zip(spans_by_word) {
            let best = spans
                .iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
                .map(|(idx, _)| idx);
            let shelf = wide(text, TEXT) + SHELF_PAD;
            for (idx, &(lo, hi)) in spans.iter().enumerate() {
                let is_best = Some(idx) == best;
                let (x0, x1) = if is_best {
                    let others: Vec<(f64, f64)> = spans
                        .iter()
                        .enumerate()
                        .filter(|(other, _)| *other != idx)
                        .map(|(_, span)| *span)
                        .collect();
                    let anchor = self.band_anchor(
                        *y,
                        (lo, hi),
                        (from, to),
                        if *above { 1.0 } else { -1.0 },
                        camera,
                        pieces,
                    );
                    extend_span((lo, hi), anchor, &others, (from, to), shelf)
                } else {
                    (lo, hi)
                };
                out.push(Center::Level {
                    from: P2::new(x0, *y),
                    to: P2::new(x1, *y),
                    text: if is_best { text.clone() } else { String::new() },
                    above: *above,
                    mode,
                    style: LevelInk::Thin,
                });
            }
        }
        out
    }

    pub(super) fn lines_in(
        &self,
        camera: &Camera,
        bodies: &[Body],
        pieces: &[Piece],
        plane: Option<Plane>,
        style: LevelInk,
    ) -> Vec<Center> {
        let Some((from, to)) = self.across(camera) else {
            return Vec::new();
        };
        if self.mode == DrawMode::Fill && self.high >= axis_span(self.room, self.up).1 - 1e-6 {
            return Vec::new();
        }
        let slab = RoomSlab::of(self.room, self.up);
        let near = bodies_in_slab(
            bodies,
            slab,
            plane.map(|pl| (camera.toward, camera.toward.dot(pl.at) - 0.01)),
        );
        let chamber_free = |p: P2| {
            let depth = camera.toward.dot(self.room.middle());
            let at = camera.right * p.x + camera.up * p.y + camera.toward * depth;
            slab.holds(at) && !near.iter().any(|body| body.contains(at))
        };
        let free = |p: P2| {
            if let Some(cut_plane) = plane {
                let depth = camera.toward.dot(cut_plane.at);
                let at = camera.right * p.x + camera.up * p.y + camera.toward * (depth - 0.01);
                return slab.holds(at) && !near.iter().any(|body| body.contains(at));
            }
            if !pieces.is_empty() {
                return pieces.iter().any(|piece| {
                    let Some(pl) = piece.plane else {
                        return false;
                    };
                    let depth = camera.toward.dot(pl.at);
                    let at = camera.right * p.x + camera.up * p.y + camera.toward * (depth - 0.01);
                    piece.holds(p) && slab.holds(at) && !near.iter().any(|body| body.contains(at))
                });
            }
            chamber_free(p)
        };
        let line_style = if self.mode == DrawMode::Bath {
            style
        } else {
            LevelInk::Thin
        };
        let mut out = Vec::new();
        let bath_labels;
        let labels: &[(f64, String, bool)] = if self.mode == DrawMode::Bath {
            bath_labels = draw::bath_callouts(self, line_style);
            &bath_labels
        } else {
            &self.words
        };
        let mut spans_by_label: Vec<Vec<(f64, f64)>> = labels
            .iter()
            .map(|(y, _, _)| merged_spans(P2::new(from, *y), P2::new(to, *y), &free))
            .collect();
        if plane.is_none() && !pieces.is_empty() && spans_by_label.iter().all(Vec::is_empty) {
            spans_by_label = labels
                .iter()
                .map(|(y, _, _)| merged_spans(P2::new(from, *y), P2::new(to, *y), &chamber_free))
                .collect();
        }
        for ((y, text, above), merged) in labels.iter().zip(spans_by_label) {
            let best = merged
                .iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
                .map(|(idx, _)| idx);
            for (idx, (lo, hi)) in merged.into_iter().enumerate() {
                out.push(Center::Level {
                    from: P2::new(lo, *y),
                    to: P2::new(hi, *y),
                    text: if Some(idx) == best {
                        text.clone()
                    } else {
                        String::new()
                    },
                    above: *above,
                    mode: self.mode,
                    style: line_style,
                });
            }
        }
        out
    }

    pub(super) fn rows(
        &self,
        camera: &Camera,
        bodies: &[Body],
        pieces: &[Piece],
        scale: f64,
        style: LevelInk,
    ) -> Vec<Stroke> {
        let Some((from, to)) = self.across(camera) else {
            return Vec::new();
        };
        let slab = RoomSlab::of(self.room, self.up);
        let mut out = Vec::new();
        for piece in pieces {
            let Some(plane) = piece.plane else { continue };
            let depth = camera.toward.dot(plane.at) - 0.01;
            let near = bodies_in_slab(bodies, slab, Some((camera.toward, depth)));
            let free = |p: P2| {
                let at = camera.right * p.x + camera.up * p.y + camera.toward * depth;
                piece.holds(p) && slab.holds(at) && !near.iter().any(|body| body.contains(at))
            };
            draw::emit(self, from, to, scale, style, &free, &mut out);
        }
        out
    }

    pub(super) fn section_rows(
        &self,
        camera: &Camera,
        bodies: &[Body],
        plane: Plane,
        scale: f64,
        style: LevelInk,
    ) -> Vec<Stroke> {
        let Some((from, to)) = self.across(camera) else {
            return Vec::new();
        };
        let slab = RoomSlab::of(self.room, self.up);
        let depth = camera.toward.dot(plane.at) - 0.01;
        let near = bodies_in_slab(bodies, slab, Some((camera.toward, depth)));
        let free = |p: P2| {
            let at = camera.right * p.x + camera.up * p.y + camera.toward * depth;
            slab.holds(at) && !near.iter().any(|body| body.contains(at))
        };
        let mut out = Vec::new();
        draw::emit(self, from, to, scale, style, &free, &mut out);
        out
    }
}

#[cfg(test)]
#[path = "level/callout.test.rs"]
mod callout;
#[cfg(test)]
#[path = "level/media.test.rs"]
mod media;
#[cfg(test)]
#[path = "level.test.rs"]
mod tests;
