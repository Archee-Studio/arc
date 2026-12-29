use super::{CELLS, Group, Last, SCRATCH, Shade};
use crate::solid::vector::V3;

impl Group<'_> {
    pub(super) fn blocks_masked(
        &self,
        ats: [(f64, f64); 4],
        pts: [V3; 4],
        depths: [f64; 4],
        open: &mut [bool; 4],
    ) {
        if self.cuts.is_empty()
            && let [part] = self.solids.as_slice()
            && let Some(ortho) = part.ortho
        {
            let active = [
                open[0] & (part.top > depths[0]) & part.area.holds(ats[0]),
                open[1] & (part.top > depths[1]) & part.area.holds(ats[1]),
                open[2] & (part.top > depths[2]) & part.area.holds(ats[2]),
                open[3] & (part.top > depths[3]) & part.area.holds(ats[3]),
            ];
            if !(active[0] | active[1] | active[2] | active[3]) {
                return;
            }
            let back = &part.leaf.back;
            let locals = [
                back.apply(pts[0]),
                back.apply(pts[1]),
                back.apply(pts[2]),
                back.apply(pts[3]),
            ];
            let blocked = ortho.blocks_batch4(locals);
            open[0] &= !(active[0] & blocked[0]);
            open[1] &= !(active[1] & blocked[1]);
            open[2] &= !(active[2] & blocked[2]);
            open[3] &= !(active[3] & blocked[3]);
            return;
        }
        SCRATCH.with(|buf| {
            let mut scratch = buf.borrow_mut();
            let cuts_empty = self.cuts.is_empty();
            for (((slot, at), p), depth) in open.iter_mut().zip(ats).zip(pts).zip(depths) {
                if !*slot || self.top <= depth || !self.area.holds(at) {
                    continue;
                }
                let hit = if cuts_empty {
                    self.blocks_bare(at, p, depth, &mut scratch)
                } else {
                    self.blocks_cut(at, p, depth, &mut scratch)
                };
                if hit {
                    *slot = false;
                }
            }
        });
    }
}

impl Shade<'_> {
    #[must_use]
    pub fn any_open4(&self, pts: [V3; 4], beside: Option<&str>, last: &Last) -> bool {
        let depths = [
            self.toward.dot(pts[0]),
            self.toward.dot(pts[1]),
            self.toward.dot(pts[2]),
            self.toward.dot(pts[3]),
        ];
        let ats = [
            (self.right.dot(pts[0]), self.up.dot(pts[0])),
            (self.right.dot(pts[1]), self.up.dot(pts[1])),
            (self.right.dot(pts[2]), self.up.dot(pts[2])),
            (self.right.dot(pts[3]), self.up.dot(pts[3])),
        ];
        let mut open = [true; 4];
        let known = last.0.get();
        if let Some(group) = self.groups.get(known)
            && beside != Some(group.path)
        {
            group.blocks_masked(ats, pts, depths, &mut open);
            if !(open[0] | open[1] | open[2] | open[3]) {
                return false;
            }
        }
        let c0 = self.place(ats[0]);
        let c1 = self.place(ats[1]);
        let c2 = self.place(ats[2]);
        let c3 = self.place(ats[3]);
        if c0 == c1 && c1 == c2 && c2 == c3 {
            let slot = c0.1 * CELLS + c0.0;
            let slice = match (self.cell_offsets.get(slot), self.cell_offsets.get(slot + 1)) {
                (Some(&s), Some(&e)) => match (usize::try_from(s), usize::try_from(e)) {
                    (Ok(s), Ok(e)) => self.cell_items.get(s..e).unwrap_or(&[]),
                    _ => &[],
                },
                _ => &[],
            };
            let min_depth = depths[0].min(depths[1]).min(depths[2]).min(depths[3]);
            for &raw_index in slice {
                let Ok(index) = usize::try_from(raw_index) else {
                    continue;
                };
                let Some(group) = self.groups.get(index) else {
                    continue;
                };
                if group.top <= min_depth {
                    break;
                }
                if index == known || beside == Some(group.path) {
                    continue;
                }
                let before = open;
                group.blocks_masked(ats, pts, depths, &mut open);
                if open != before {
                    last.0.set(index);
                    if !(open[0] | open[1] | open[2] | open[3]) {
                        return false;
                    }
                }
            }
            return open[0] | open[1] | open[2] | open[3];
        }
        open.into_iter()
            .zip(pts)
            .any(|(is_open, p)| is_open && !self.blocks(p, beside, last))
    }
}
