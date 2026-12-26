use std::cmp::Ordering;

use super::{LockDrift, LockedPack};

fn key(pack: &LockedPack) -> (&str, &str) {
    (pack.name.as_str(), pack.source.as_str())
}

fn sorted_unique(packs: &[LockedPack]) -> bool {
    packs
        .windows(2)
        .all(|w| w.first().zip(w.get(1)).is_none_or(|(a, b)| key(a) < key(b)))
}

fn pack_order(packs: &[LockedPack]) -> Vec<usize> {
    let mut ord: Vec<usize> = (0..packs.len()).collect();
    ord.sort_by(|&a, &b| match (packs.get(a), packs.get(b)) {
        (Some(x), Some(y)) => key(x).cmp(&key(y)),
        _ => Ordering::Equal,
    });
    ord
}

fn at<'a>(packs: &'a [LockedPack], ord: Option<&[usize]>, pos: usize) -> Option<&'a LockedPack> {
    let idx = ord.map_or(Some(pos), |o| o.get(pos).copied())?;
    packs.get(idx)
}

fn end_of(packs: &[LockedPack], ord: Option<&[usize]>, start: usize) -> usize {
    if ord.is_none() {
        return start;
    }
    let Some(first) = at(packs, ord, start) else {
        return start;
    };
    let (target, mut cur) = (key(first), start);
    while at(packs, ord, cur.saturating_add(1)).is_some_and(|p| key(p) == target) {
        cur = cur.saturating_add(1);
    }
    cur
}

fn missing(pack: &LockedPack) -> LockDrift {
    LockDrift::MissingPack {
        name: pack.name.clone(),
        source: pack.source.clone(),
    }
}

pub(super) fn packs(exp: &[LockedPack], act: &[LockedPack], drift: &mut Vec<LockDrift>) {
    let eo = (!sorted_unique(exp)).then(|| pack_order(exp));
    let ao = (!sorted_unique(act)).then(|| pack_order(act));
    let (er, ar) = (eo.as_deref(), ao.as_deref());
    let (mut ei, mut ai, mut extra) = (0usize, 0usize, Vec::new());
    while ei < exp.len() || ai < act.len() {
        let (ee, ae) = (end_of(exp, er, ei), end_of(act, ar, ai));
        match (at(exp, er, ee), at(act, ar, ae)) {
            (Some(ep), Some(ap)) => match key(ep).cmp(&key(ap)) {
                Ordering::Less => {
                    drift.push(missing(ep));
                    ei = ee.saturating_add(1);
                }
                Ordering::Greater => {
                    extra.push(ae);
                    ai = ae.saturating_add(1);
                }
                Ordering::Equal => {
                    if ep.sha256 != ap.sha256 {
                        drift.push(LockDrift::PackHashMismatch {
                            name: ep.name.clone(),
                            source: ep.source.clone(),
                            expected_sha256: ep.sha256.clone(),
                            actual_sha256: ap.sha256.clone(),
                        });
                    }
                    ei = ee.saturating_add(1);
                    ai = ae.saturating_add(1);
                }
            },
            (Some(ep), None) => {
                drift.push(missing(ep));
                ei = ee.saturating_add(1);
            }
            (None, Some(_)) => {
                extra.push(ae);
                ai = ae.saturating_add(1);
            }
            (None, None) => break,
        }
    }
    drift.extend(
        extra
            .into_iter()
            .filter_map(|pos| at(act, ar, pos))
            .map(|ap| LockDrift::UnexpectedPack {
                name: ap.name.clone(),
                source: ap.source.clone(),
            }),
    );
}
