mod draw;
mod fill;
mod parse;

use arc_machine::Node;
use arc_kernel::solid::{Body, Box3, V3};

pub(crate) use crate::project::hatch::clear::Label;
pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::paper::{ARROW, Anchor, Item, Lead, TEXT, Words, wide};
use crate::layout::marks::Frame;
use crate::project::view::camera::Camera;
use crate::project::view::detail::sifted;
use crate::project::view::lines::Center;
use crate::project::view::open::Piece;
use crate::project::view::sight::Plane;

pub(crate) use crate::project::view::level::draw::{LevelInk, draw_center};
pub(crate) use crate::project::view::level::fill::{FillJob, FillSet};

const ROW: f64 = 2.0 * TEXT;
const DESCENT: f64 = 0.44 * TEXT;
const ASCENT: f64 = 1.48 * TEXT;
const GAP: f64 = 0.8;
const FINE: u32 = 240;
const SLIDES: u32 = 80;
const RISES: u32 = 8;
const REACHES: u32 = 20;
const STEP: f64 = 3.0;
const OUT: f64 = 5.0;
const LEADER_COST: f64 = 24.0;
const LINE_COST: f64 = 2.0;
const BESIDE: f64 = 1.5;
const NEAR_MARGIN: f64 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MediumKind {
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
    pub(crate) fn parse(text: &str) -> Option<Self> {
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

    pub(crate) const fn noun(self) -> &'static str {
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

    pub(crate) const fn default_mode(self) -> DrawMode {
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
pub(crate) enum DrawMode {
    Bath,
    Surface,
    Fill,
}

impl DrawMode {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "bath" => Some(Self::Bath),
            "surface" => Some(Self::Surface),
            "fill" => Some(Self::Fill),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Medium {
    pub(crate) of: String,
    pub(crate) room: Box3,
    pub(crate) kind: MediumKind,
    pub(crate) mode: DrawMode,
    pub(crate) up: V3,
    pub(crate) high: f64,
    pub(crate) words: Vec<(f64, String, bool)>,
    pub(crate) views: Option<Vec<String>>,
}

pub(crate) fn read(root: &Node) -> Result<Vec<Medium>, String> {
    parse::read(root)
}

pub(crate) fn axis_span(room: Box3, axis: V3) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for corner in room.corners() {
        let p = corner.dot(axis);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

fn ortho_basis(up: V3) -> (V3, V3) {
    let seed = if up.x.abs() < 0.9 { V3::X } else { V3::Y };
    let u = up.cross(seed).unit();
    let v = up.cross(u).unit();
    (u, v)
}

fn halves(text: &str) -> Vec<&str> {
    let cuts = text.match_indices(' ').map(|(at, _)| text.split_at(at));
    let long = |(a, b): &(&str, &str)| wide(a, TEXT).max(wide(b.trim_start(), TEXT));
    cuts.min_by(|a, b| long(a).total_cmp(&long(b)))
        .map_or_else(Vec::new, |(a, b)| vec![a, b.trim_start()])
}

pub(crate) fn label(center: &Center, frame: &Frame, around: Box2) -> Option<Label> {
    let Center::Level {
        from,
        to,
        text,
        above,
        mode,
        style,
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
    let near_lo = (seg_lo - NEAR_MARGIN).max(around.low.x + 1.0);
    let near_hi = (seg_hi + NEAR_MARGIN).min(around.high.x - 1.0);
    let scopes = [
        (seg_lo, seg_hi, 0.0),
        (near_lo, near_hi, 14.0),
    ];
    for (lo_bound, hi_bound, scope_cost) in scopes {
        for (rows, late) in [(&whole[..], 0.0), (&halves(text)[..], 12.0)] {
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
    if *mode == DrawMode::Bath {
        let inward = if mid.x < around.low.mix(around.high, 0.5).x {
            1.0
        } else {
            -1.0
        };
        let long = wide(text, TEXT);
        for (tip, way) in [(b, 1.0), (a, -1.0)] {
            let far = if way == inward { LINE_COST } else { 2.0 * LEADER_COST };
            for slide in 0..=REACHES {
                let slide = STEP * f64::from(slide);
                let start = tip.shift(way * (slide + STEP / 2.0), 0.0);
                let end = start.shift(way * (long + STEP / 2.0), 0.0);
                if end.x < around.low.x || end.x > around.high.x {
                    break;
                }
                for (up, usual) in [(BESIDE, *above), (-BESIDE - TEXT, !*above)] {
                    choices.push((
                        far + slide / 5.0 + if usual { 0.0 } else { LINE_COST },
                        vec![
                            Item::Stroke(Stroke {
                                ink: style.stroke(),
                                path: Path2::Line(tip, end),
                            }),
                            words(start.shift(way * long / 2.0, up), text, Anchor::Middle),
                        ],
                    ));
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

impl Medium {
    pub(crate) fn shows(&self, name: &str) -> bool {
        self.views
            .as_ref()
            .is_none_or(|views| views.iter().any(|view| view == name))
    }

    pub(crate) fn noun(&self) -> &'static str {
        self.kind.noun()
    }

    pub(crate) fn said(&self) -> Vec<(&str, f64)> {
        self.words
            .iter()
            .map(|(at, text, _)| (text.as_str(), *at))
            .collect()
    }

    pub(crate) fn across(&self, camera: &Camera) -> Option<(f64, f64)> {
        if camera.up.dot(self.up) < 1.0 - 1e-9 {
            return None;
        }
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for corner in self.room.corners() {
            let x = camera.flat(corner).x;
            lo = lo.min(x);
            hi = hi.max(x);
        }
        Some((lo, hi))
    }

    pub(crate) fn lines_in(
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
        let free = |p: P2| {
            if let Some(cut_plane) = plane {
                let depth = camera.toward.dot(cut_plane.at);
                let at = camera.right * p.x + camera.up * p.y + camera.toward * (depth - 0.01);
                return !bodies.iter().any(|body| body.contains(at)) && self.holds(at);
            }
            if !pieces.is_empty() {
                return pieces.iter().any(|piece| {
                    let Some(pl) = piece.plane else {
                        return false;
                    };
                    let depth = camera.toward.dot(pl.at);
                    let at = camera.right * p.x + camera.up * p.y + camera.toward * (depth - 0.01);
                    piece.holds(p) && !bodies.iter().any(|body| body.contains(at)) && self.holds(at)
                });
            }
            let depth = camera.toward.dot(self.room.middle());
            let at = camera.right * p.x + camera.up * p.y + camera.toward * depth;
            !bodies.iter().any(|body| body.contains(at)) && self.holds(at)
        };
        let line_style = if self.mode == DrawMode::Bath {
            style
        } else {
            LevelInk::Thin
        };
        let mut out = Vec::new();
        let labels = if self.mode == DrawMode::Bath {
            draw::bath_callouts(self, line_style)
        } else {
            self.words.clone()
        };
        for (y, text, above) in &labels {
            let row = Path2::Line(P2::new(from, *y), P2::new(to, *y));
            let mut spans: Vec<(f64, f64)> = sifted(&row, FINE, &free)
                .into_iter()
                .filter_map(|seg| match seg {
                    Path2::Line(a, b) => {
                        let (lo, hi) = (a.x.min(b.x), a.x.max(b.x));
                        (hi - lo > 1e-3).then_some((lo, hi))
                    }
                    _ => None,
                })
                .collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut merged: Vec<(f64, f64)> = Vec::new();
            for (lo, hi) in spans {
                if let Some(last) = merged.last_mut()
                    && lo <= last.1 + 1e-6
                {
                    last.1 = last.1.max(hi);
                } else {
                    merged.push((lo, hi));
                }
            }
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

    pub(crate) fn rows(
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
        let mut out = Vec::new();
        for piece in pieces {
            let Some(plane) = piece.plane else { continue };
            let depth = camera.toward.dot(plane.at);
            let free = |p: P2| {
                let at = camera.right * p.x + camera.up * p.y + camera.toward * (depth - 0.01);
                piece.holds(p) && !bodies.iter().any(|body| body.contains(at)) && self.holds(at)
            };
            draw::emit(self, from, to, scale, style, &free, &mut out);
        }
        out
    }

    pub(crate) fn section_rows(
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
        let depth = camera.toward.dot(plane.at);
        let free = |p: P2| {
            let at = camera.right * p.x + camera.up * p.y + camera.toward * (depth - 0.01);
            !bodies.iter().any(|body| body.contains(at)) && self.holds(at)
        };
        let mut out = Vec::new();
        draw::emit(self, from, to, scale, style, &free, &mut out);
        out
    }

    fn holds(&self, p: V3) -> bool {
        let (u, v) = ortho_basis(self.up);
        let (u_lo, u_hi) = axis_span(self.room, u);
        let (v_lo, v_hi) = axis_span(self.room, v);
        let (pu, pv) = (p.dot(u), p.dot(v));
        (u_lo - 1e-9..=u_hi + 1e-9).contains(&pu) && (v_lo - 1e-9..=v_hi + 1e-9).contains(&pv)
    }
}
