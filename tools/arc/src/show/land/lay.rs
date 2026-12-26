use arc_design::Node;
use arc_solid::{Box3, Leaf, Shape};

use super::Bore;
use super::Lay;
use crate::body::apart::{clear, hosts};
use crate::body::meet::{ALL, Piece, Side, Tie, along, ties};
use crate::body::seat::{Seat, last, round};
use crate::verify::under;

const NEAR: f64 = 0.01;
const SHOWN: usize = 2;

#[derive(Default)]
pub(super) struct Ties {
    pub(super) touches: Vec<String>,
    pub(super) clear: Vec<String>,
}

fn joined(spans: impl Iterator<Item = Box3>) -> Option<Box3> {
    spans.reduce(|a, b| a.joined(&b))
}

fn within(node: &Node, piece: &Piece) -> String {
    let home = node.path.rsplit_once('.').map_or("", |(home, _)| home);
    let rest = piece.path.strip_prefix(home);
    let rest = rest.and_then(|rest| rest.strip_prefix('.'));
    rest.unwrap_or("").to_owned()
}

fn add(list: &mut Vec<String>, text: String) {
    if !list.contains(&text) {
        list.push(text);
    }
}

fn wall(span: &Box3, side: Side) -> f64 {
    along(if side.high { span.high } else { span.low }, side.axis)
}

impl Lay<'_> {
    fn home(&self, path: &str) -> Option<&Piece> {
        self.pieces.iter().find(|piece| piece.path == path)
    }

    pub(super) fn stood<'s>(&self, node: &'s Node) -> (Ties, Option<Seat<'s>>) {
        let mut out = Ties::default();
        if node.host.is_none() {
            return (out, None);
        }
        let own: Vec<&Piece> = self
            .pieces
            .iter()
            .filter(|piece| under(&piece.path, &node.path))
            .collect();
        let others = self
            .pieces
            .iter()
            .filter(|piece| !under(&piece.path, &node.path));
        let stated = hosts(node);
        let mut faces: Vec<(&Piece, Side)> = Vec::new();
        let mut held: Vec<&Piece> = Vec::new();
        let mut gaps: Vec<(&Piece, Side, f64)> = Vec::new();
        for other in others {
            let name = self.name(&other.path);
            let each = own.iter().filter(|piece| piece.copy == 0);
            let found: Vec<Tie> = each.flat_map(|piece| ties(piece, other)).collect();
            let holds = found.iter().any(|tie| tie.holds());
            if holds {
                held.push(other);
            }
            for tie in found {
                match tie {
                    Tie::Face(side) => {
                        add(&mut out.touches, format!("{name}.{}", side.name()));
                        faces.push((other, side));
                    }
                    Tie::Skin => add(&mut out.touches, name.clone()),
                    Tie::Shared => add(&mut out.clear, format!("shares space with {name}")),
                    Tie::Clear(side, gap) if !holds => gaps.push((other, side, gap)),
                    Tie::Clear(..) | Tie::Apart => {}
                }
            }
        }
        for host in &stated {
            let there = self.home(host).is_some();
            if there && !held.iter().any(|piece| piece.path == *host) {
                let name = self.name(host);
                out.clear
                    .push(format!("does not touch {name}, which it is joined on"));
            }
        }
        let Some(span) = joined(
            own.iter()
                .filter(|piece| piece.copy == 0)
                .map(|one| one.span),
        ) else {
            return (out, None);
        };
        let size = span.size();
        let most = size.x.max(size.y).max(size.z);
        let rests = |side: &Side| faces.iter().any(|(_, face)| face.axis == side.axis);
        gaps.retain(|(_, side, gap)| *gap <= most && !rests(side));
        gaps.sort_by(|a, b| a.2.total_cmp(&b.2));
        let known = |piece: &Piece| stated.contains(&piece.path);
        let floats = gaps.iter().find(|(piece, ..)| known(piece)).copied();
        for (other, side, gap) in gaps.into_iter().take(SHOWN) {
            add(&mut out.clear, clear(&self.name(&other.path), (side, gap)));
        }
        let mut copies: Vec<Box3> = Vec::new();
        let most = own.iter().map(|piece| piece.copy).max().unwrap_or(0);
        for copy in 0..=most {
            let spans = own.iter().filter(|piece| piece.copy == copy);
            copies.extend(joined(spans.map(|piece| piece.span)));
        }
        let asked = held.iter().find(|piece| known(piece)).copied();
        let faced = faces.iter().any(|(piece, _)| known(piece));
        if faced {
            faces.retain(|(piece, _)| known(piece));
        } else if asked.is_some() {
            faces.clear();
        }
        let mut chosen: Vec<(&Piece, Side)> = Vec::new();
        for (piece, side) in faces {
            if chosen.len() < 2 && !chosen.iter().any(|(_, known)| known.axis == side.axis) {
                chosen.push((piece, side));
            }
        }
        let base = chosen.first().map(|(piece, _)| *piece);
        let Some(base) = base.or(asked).or_else(|| held.first().copied()) else {
            let seat = floats.map(|(base, side, gap)| Seat {
                node,
                spans: copies,
                centres: [false; 3],
                faces: vec![(within(node, base), side)],
                host: within(node, base),
                base: base.span,
                place: "on",
                lift: gap,
            });
            return (out, seat);
        };
        let seat = Seat {
            node,
            spans: copies,
            centres: match own.as_slice() {
                [only, ..] if own.iter().all(|piece| piece.path == only.path) => round(&only.body),
                _ => [false; 3],
            },
            faces: chosen
                .iter()
                .map(|(piece, side)| (within(node, piece), *side))
                .collect(),
            host: within(node, base),
            base: base.span,
            place: "on",
            lift: 0.0,
        };
        (out, Some(seat))
    }

    fn side(&self, node: &Node) -> Option<(&Piece, Option<Side>)> {
        let text = node.seat.hosts.first()?;
        let piece = self.home(hosts(node).first()?)?;
        let side = ALL.into_iter().find(|side| side.name() == last(text));
        Some((piece, side.filter(|_| text.contains('.'))))
    }

    pub(super) fn sunk<'s>(&self, node: &'s Node, leaves: &[&Leaf]) -> Option<Seat<'s>> {
        let (piece, side) = self.side(node)?;
        let whole = leaves
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a.path == b.path));
        let spans: Vec<Box3> = if whole {
            leaves.iter().map(|leaf| leaf.bounds).collect()
        } else {
            joined(leaves.iter().map(|leaf| leaf.bounds))
                .into_iter()
                .collect()
        };
        let first = spans.first()?;
        let flush = |side: &Side| (wall(first, *side) - wall(&piece.span, *side)).abs() < NEAR;
        let side = match side {
            Some(side) => Some(side).filter(flush),
            None => {
                let mut all = ALL.into_iter().filter(flush);
                all.next().filter(|_| all.next().is_none())
            }
        };
        let name = within(node, piece);
        let centres = match leaves {
            [leaf, ..] if whole && matches!(leaf.shape, Shape::Turn { .. }) => {
                [0, 1, 2].map(|axis| along(leaf.pose.x, axis).abs() < 1e-6)
            }
            _ => [false; 3],
        };
        Some(Seat {
            node,
            spans,
            centres,
            faces: side.map(|side| (name.clone(), side)).into_iter().collect(),
            host: name,
            base: piece.span,
            place: "in",
            lift: 0.0,
        })
    }

    pub(super) fn bored<'s>(&self, node: &'s Node, bores: &[Bore<'_>]) -> Option<Seat<'s>> {
        let first = bores.first()?;
        let side = Side::of(-first.way)?;
        let start = |piece: &Piece| {
            let spans = piece.body.spans(first.from - first.way, first.way);
            let solid = piece.body.leaves.iter().filter(|leaf| !leaf.cut);
            let hit = solid.flat_map(|leaf| {
                let lone = arc_solid::Body {
                    path: String::new(),
                    leaves: vec![leaf.clone()],
                };
                lone.spans(first.from - first.way, first.way)
            });
            let near = hit.chain(spans).map(|(a, _)| a - 1.0);
            near.filter(|a| *a > -NEAR).min_by(f64::total_cmp)
        };
        let stated = hosts(node);
        let met = self
            .pieces
            .iter()
            .filter_map(|piece| Some((piece, start(piece)?)));
        let at = |piece: &Piece| !stated.contains(&piece.path);
        let (piece, gap) =
            met.min_by(|a, b| (at(a.0), a.1).0.cmp(&at(b.0)).then(a.1.total_cmp(&b.1)))?;
        let name = within(node, piece);
        let spans = bores.iter().map(|bore| Box3 {
            low: bore.from,
            high: bore.from,
        });
        let sunk = gap.abs() < NEAR;
        Some(Seat {
            node,
            spans: spans.collect(),
            centres: [true; 3].map(|_| true),
            faces: if sunk {
                vec![(name.clone(), side)]
            } else {
                Vec::new()
            },
            host: name,
            base: piece.span,
            place: "in",
            lift: 0.0,
        })
    }
}
