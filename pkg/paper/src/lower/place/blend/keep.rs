use crate::lower::model::{Piece, Round};
use arc_kernel::solid::{Body, FeatureKind, Leaf, Pose, Trim};

use super::super::Placer;
use super::super::spot::Spot;
use super::super::things::Things;
use super::super::types::{Found, Placed, Wrong, path_text};
use super::edge::Run;
use super::pick::{Item, WORDS, sides};
use super::{Lump, Made};

pub(super) struct KeepArgs {
    pub(super) index: usize,
    pub(super) own: usize,
    pub(super) found: Made,
    pub(super) size: f64,
}

impl Placer<'_> {
    fn under(&self, id: usize, inner: usize) -> Found<bool> {
        if id == inner {
            return Ok(true);
        }
        let mut home = self.entry(inner)?.home;
        while let Some(at) = home {
            if at == id {
                return Ok(true);
            }
            home = self.entry(at)?.home;
        }
        Ok(false)
    }

    pub(super) fn picked(
        &self,
        id: usize,
        item: &Item,
        (solid, lumps): (&Body, &[Lump]),
        things: &Things,
    ) -> Found<Vec<Run>> {
        let mut groups = Vec::new();
        for path in &item.paths {
            let spot: Spot = self.spot(id, path, things)?;
            let mut own = Vec::new();
            for lump in lumps.iter().filter(|lump| lump.child == spot.child) {
                if self.under(spot.id, lump.solid)? {
                    own.push(lump);
                }
            }
            if own.is_empty() {
                return Err(Wrong::new(
                    format!(
                        "`{}` is a part of its own, not a shape melted into this one",
                        path_text(path)
                    ),
                    "put the fillet or chamfer inside that part",
                ));
            }
            let face = if spot.face {
                let name = path.last().map_or("", String::as_str);
                self.face(spot.id, name)?
            } else {
                None
            };
            groups.push(sides(own.into_iter(), face.as_ref()));
        }
        let found = match groups.as_slice() {
            [one] => item.runs(solid, one, &sides(lumps.iter(), None)),
            [one, two] => item.runs(solid, one, two),
            _ => {
                return Err(Wrong::new(
                    format!("`{}` does not name an edge", item.text),
                    format!(
                        "name one face or shape, or the two that meet: \"base.top wall.front\"; {} narrow it",
                        WORDS.join(", ")
                    ),
                ));
            }
        };
        let text = &item.text;
        match found {
            Err(()) => Err(Wrong::new(
                format!(
                    "`{text}` meets along a bent edge, neither straight nor a circle, which cannot be rounded or chamfered yet"
                ),
                "name the other edges by their two faces and leave this one out, or note it on the sheet",
            )),
            Ok(found) if found.is_empty() => Err(Wrong::new(
                format!("there is no open edge at `{text}`"),
                "name two faces that meet, such as \"base.top wall.front\", or one face for all edges around it",
            )),
            Ok(found) => Ok(found),
        }
    }

    pub(super) fn keep(
        &self,
        args: KeepArgs,
        lumps: &mut Vec<Lump>,
        placed: &mut Placed,
    ) -> Found<()> {
        let mut solids: Vec<usize> = Vec::new();
        for (at, trim) in args.found.refills {
            let Some(lump) = lumps.get_mut(at) else {
                continue;
            };
            lump.leaf = lump.leaf.clone().trimmed(std::slice::from_ref(&trim));
            if !solids.contains(&lump.solid) {
                solids.push(lump.solid);
            }
        }
        for solid in solids {
            let copies: Vec<&Lump> = lumps.iter().filter(|lump| lump.solid == solid).collect();
            let first = copies.first().map_or(0, |lump| lump.copy);
            let trims = |copy: usize| -> Vec<&[Leaf]> {
                let own = copies.iter().filter(|lump| lump.copy == copy);
                own.map(|lump| lump.leaf.trims.as_slice()).collect()
            };
            if !copies
                .iter()
                .all(|lump| alike(&trims(lump.copy), &trims(first)))
            {
                let name = self.entry(solid)?.name.clone();
                return Err(Wrong::new(
                    format!("the copies of `{name}` do not all have this edge"),
                    "make the copy that differs a shape of its own",
                ));
            }
            let refills = trims(first)
                .into_iter()
                .map(|leaves| {
                    leaves
                        .iter()
                        .map(|leaf| Trim {
                            shape: leaf.shape.clone(),
                            pose: leaf.pose,
                            kind: leaf.kind,
                        })
                        .collect()
                })
                .collect();
            let _ = self.refills.borrow_mut().insert(solid, refills);
        }
        let mut pieces = Vec::new();
        let mut kind = FeatureKind::Plain;
        for (trim, cut) in args.found.trims.into_iter().zip(args.found.cuts) {
            kind = trim.kind;
            let leaf = Leaf::new(String::new(), trim.shape.clone(), trim.pose).with_kind(trim.kind);
            lumps.push(Lump {
                child: args.index,
                solid: args.own,
                copy: 0,
                seat: Pose::default(),
                leaf: if cut { leaf.hole() } else { leaf },
            });
            pieces.push(Piece {
                shape: trim.shape,
                pose: trim.pose,
                cut,
                trims: Vec::new(),
            });
        }
        if let Some(child) = placed.children.get_mut(args.index) {
            child.rounds.push(Round {
                size: args.size,
                pieces,
                kind,
            });
        }
        Ok(())
    }
}

fn alike(one: &[&[Leaf]], two: &[&[Leaf]]) -> bool {
    one.len() == two.len()
        && one.iter().zip(two).all(|(a, b)| {
            a.len() == b.len()
                && a.iter().all(|leaf| {
                    b.iter().any(|other| {
                        let (p, q) = (leaf.bounds, other.bounds);
                        (p.low - q.low).size() < 1e-3 && (p.high - q.high).size() < 1e-3
                    })
                })
        })
}
