use arc_cad::{P2, Path2};

use super::tell::{Bench, Gap};
use crate::page::{short, spot};

fn jump(gone: &Gap, made: &Gap, near: f64) -> Option<P2> {
    if gone.ink != made.ink || (gone.path.length() - made.path.length()).abs() > 2.0 * near {
        return None;
    }
    match (&gone.path, &made.path) {
        (Path2::Line(a, b), Path2::Line(c, d)) => {
            let lean = a.way(*b).left().dot(c.way(*d)).abs();
            let (p, q) = (a.mix(*b, 0.5), c.mix(*d, 0.5));
            (lean < 0.01).then(|| P2::new(p.x - q.x, p.y - q.y))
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
            let (a, b) = (gone.path.at(0.5), made.path.at(0.5));
            let by = P2::new(p.x - q.x, p.y - q.y);
            let same = (a.x - b.x - by.x).hypot(a.y - b.y - by.y) < 2.0 * near;
            ((r - s).abs() < near && (same || gone.path.closed())).then_some(by)
        }
        _ => None,
    }
}

type Pairs = Vec<(usize, usize)>;

impl Bench<'_> {
    fn explained(&self, gone: &[Gap], mine: &[(usize, &Gap)], by: P2) -> Pairs {
        let mut used: Vec<usize> = Vec::new();
        let mut out = Vec::new();
        for (index, made) in mine {
            let found = gone.iter().enumerate().find(|(other, one)| {
                !used.contains(other)
                    && jump(one, made, self.near).is_some_and(|own| own.to(by) < 3.0 * self.near)
            });
            if let Some((other, _)) = found {
                used.push(other);
                out.push((other, *index));
            }
        }
        out
    }

    pub(super) fn shifted(
        &self,
        gone: &mut Vec<Gap>,
        extra: &mut Vec<Gap>,
    ) -> (Vec<String>, Vec<Path2>) {
        let owners: Vec<String> = extra.iter().map(|gap| self.by(gap)).collect();
        let mut names = owners.clone();
        names.sort();
        names.dedup();
        let (mut ones, mut twos): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
        let mut said = Vec::new();
        for name in names {
            let mine: Vec<(usize, &Gap)> = extra
                .iter()
                .enumerate()
                .filter(|(index, _)| owners.get(*index) == Some(&name))
                .collect();
            let mut best: Option<(Pairs, P2)> = None;
            for (_, made) in &mine {
                for by in gone.iter().filter_map(|one| jump(one, made, self.near)) {
                    let pairs = self.explained(gone, &mine, by);
                    let better = best.as_ref().is_none_or(|(old, was)| {
                        let size = |p: &P2| p.to(P2::default());
                        pairs.len() > old.len() || pairs.len() == old.len() && size(&by) < size(was)
                    });
                    if better {
                        best = Some((pairs, by));
                    }
                }
            }
            let Some((pairs, by)) = best else { continue };
            let enough = pairs.len() > 2 || pairs.len() == 2 && mine.len() == 2;
            let fresh = pairs.iter().all(|(one, _)| !ones.contains(one));
            if !enough || !fresh || 2 * pairs.len() < mine.len() || by.to(P2::default()) < self.near
            {
                continue;
            }
            let tidy = P2::new(by.x, by.y);
            said.push(format!(
                "misplaced: {name} is right in shape, move it by {} in this view ({} of its {} lines then fit)",
                spot(tidy),
                short(f64::from(u32::try_from(pairs.len()).unwrap_or(0))),
                mine.len()
            ));
            for (one, two) in pairs {
                ones.push(one);
                twos.push(two);
            }
        }
        let lost = ones.iter().filter_map(|index| gone.get(*index));
        let lost = lost.map(|gap| gap.path.clone()).collect();
        let keep = |all: &mut Vec<Gap>, used: &[usize]| {
            let mut index = 0;
            all.retain(|_| {
                index += 1;
                !used.contains(&(index - 1))
            });
        };
        keep(gone, &ones);
        keep(extra, &twos);
        (said, lost)
    }
}
