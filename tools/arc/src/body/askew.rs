use arc_design::{Design, Node};
use arc_solid::{Body, Leaf, V3};

use crate::ask::note::{Note, note};
use crate::show::land::{Bore, bore, features, filled, number, room, toward};
use crate::verify::under;

const NEAR: f64 = 0.01;
const WAYS: [V3; 3] = [V3::X, V3::Y, V3::Z];
const LEAST: f64 = 0.25;
const LONG: f64 = 2.0;
const STEPS: [f64; 5] = [0.05, 0.25, 0.5, 0.75, 0.95];

struct Cut<'c> {
    node: &'c Node,
    bores: Vec<Bore<'c>>,
    solid: &'c Body,
    root: &'c str,
}

impl Cut<'_> {
    fn name<'p>(&self, path: &'p str) -> &'p str {
        let rest = path.strip_prefix(self.root);
        rest.map_or(path, |rest| rest.trim_start_matches('.'))
    }

    fn other(&self) -> Option<(String, &'static str)> {
        let host = self.node.host.as_deref()?;
        let solid = |leaf: &&Leaf| under(&leaf.path, host);
        if !self.solid.leaves.iter().any(|leaf| solid(&leaf)) {
            return None;
        }
        let hit = |leaf: &&Leaf| {
            let lone = Body {
                path: String::new(),
                leaves: vec![(*leaf).clone()],
            };
            self.bores.iter().any(|bore| bore.met(&lone) > NEAR)
        };
        let met: Vec<&Leaf> = self.solid.leaves.iter().filter(hit).collect();
        let first = met.first()?;
        if met.iter().any(solid) {
            return None;
        }
        let beside = |leaf: &Leaf| {
            let inside = |(bore, part): (&Bore<'_>, f64)| {
                let at = bore.from + bore.way * (bore.long * part);
                let (low, high) = (leaf.bounds.low, leaf.bounds.high);
                WAYS.iter().all(|way| {
                    let at = at.dot(*way);
                    at > low.dot(*way) + NEAR && at < high.dot(*way) - NEAR
                })
            };
            let spots = self.bores.iter();
            let mut spots = spots.flat_map(|bore| STEPS.map(|part| (bore, part)));
            spots.any(inside)
        };
        if self.solid.leaves.iter().filter(solid).any(beside) {
            return None;
        }
        Some((
            format!(
                "this hole was joined to `{}` but cuts `{}`",
                self.name(host),
                self.name(&first.path)
            ),
            "join it to a face of the solid it should cut, or use `in` in place of `on`",
        ))
    }

    fn along(&self) -> Option<(String, &'static str)> {
        self.bores.iter().find_map(|bore| {
            let (from, to) = bore.run(self.solid)?;
            let heart = bore.heart(self.solid)?;
            let thin = WAYS
                .iter()
                .filter(|way| way.dot(bore.way).abs() < NEAR)
                .map(|way| (room(self.solid, heart, *way), room(self.solid, heart, -*way)))
                .filter(|(a, b)| *a > NEAR && *b > NEAR)
                .min_by(|one, two| (one.0 + one.1).total_cmp(&(two.0 + two.1)))?;
            let thick = thin.0 + thin.1;
            let blind = to > bore.long + NEAR;
            let way = toward([bore.way.x, bore.way.y, bore.way.z]);
            if bore.r > thin.0 + NEAR && bore.r > thin.1 + NEAR && to - from > LONG * thick {
                return Some((
                    format!(
                        "this hole runs {way} inside a plate {} thick and breaks out of both its sides",
                        number(thick)
                    ),
                    "join it to the wide face of the plate, so that it goes through the thickness",
                ));
            }
            let meant = (bore.long - thick).abs() < NEAR && bore.r > thick / 4.0;
            (blind && meant && to - from > LONG * thick).then(|| {
                (
                    format!(
                        "this hole is as deep as the plate is thick ({}), but runs {way} along the plate and ends inside it",
                        number(thick)
                    ),
                    "join it to the wide face of the plate, so that it goes through the thickness",
                )
            })
        })
    }

    fn copies(&self) -> Option<(String, &'static str)> {
        let last = self.bores.last()?;
        let twins = self
            .bores
            .iter()
            .filter(|bore| bore.leaf.path == last.leaf.path);
        let twins: Vec<&Bore<'_>> = twins.collect();
        let count = twins.len();
        let same = |one: &Bore<'_>, two: &Bore<'_>| (one.from - two.from).size() < NEAR;
        let again = twins.iter().enumerate().filter(|(index, one)| {
            let mut before = twins.iter().take(*index);
            before.any(|two| same(one, two))
        });
        let again = again.count();
        if again > 0 {
            return Some((
                format!("{again} of its {count} copies lie on top of another copy"),
                "a list in `at` or `across` already makes one copy per value; leave `count` out",
            ));
        }
        let lost = twins.iter().filter(|bore| bore.met(self.solid) < NEAR);
        let lost = lost.count();
        (lost > 0 && lost < count).then(|| {
            (
                format!("{lost} of its {count} copies touch no material"),
                "`at` and `across` lists make every pair, and `count` repeats them all; see `arc read` for each centre",
            )
        })
    }

    fn shallow(&self) -> Option<(String, &'static str)> {
        self.bores.iter().find_map(|bore| {
            let (from, to) = bore.run(self.solid)?;
            let met = to.min(bore.long) - from.max(0.0);
            let blind = to > bore.long + NEAR;
            (blind && from > NEAR && met < LEAST * bore.long).then(|| {
                (
                    format!(
                        "only {} of its {} mm depth is in material; the rest is in the air",
                        number(met),
                        number(bore.long)
                    ),
                    "check `lift`, or join it `in` the face",
                )
            })
        })
    }
}

pub(crate) fn askew(design: &Design, bodies: &[Body], out: &mut Vec<Note>) {
    for body in bodies {
        let solid = filled(body);
        for node in features(&design.root) {
            let own = body
                .leaves
                .iter()
                .filter(|leaf| under(&leaf.path, &node.path));
            let own: Vec<&Leaf> = own.collect();
            if own.is_empty() || own.iter().any(|leaf| !leaf.cut) {
                continue;
            }
            let cut = Cut {
                node,
                bores: own.iter().filter_map(|leaf| bore(leaf, &solid)).collect(),
                solid: &solid,
                root: &design.root.path,
            };
            let found = [cut.other(), cut.along(), cut.copies(), cut.shallow()];
            out.extend(
                found
                    .into_iter()
                    .flatten()
                    .map(|(say, fix)| note(design, &node.path, say, fix)),
            );
        }
    }
}
