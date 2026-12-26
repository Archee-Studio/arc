use acadrust::entities::{Leader, LeaderCreationType, Solid, Wipeout};
use acadrust::{EntityType, Handle, Vector2};

use super::order::leader_arrow_xdata;
use super::setup::{DOTTED, STYLE};
use super::tie::react;
use super::{Made, Writer};
use crate::flat::{Ink, P2};
use crate::paper::{Lead, TEXT};

impl Writer {
    pub(super) fn arrow(
        &mut self,
        tip: P2,
        from: P2,
        size: f64,
        owner: Option<Handle>,
    ) -> Made<()> {
        let way = tip.way(from);
        let base = tip.along(way, size);
        let side = way.left();
        let solid = Solid::triangle(
            self.v3(tip),
            self.v3(base.along(side, size / 6.0)),
            self.v3(base.along(side, -size / 6.0)),
        );
        self.put(EntityType::Solid(solid), Ink::Dim, owner)
            .map(|_| ())
    }

    pub(super) fn fill(&mut self, points: &[P2], owner: Option<Handle>) -> Made<()> {
        let Some((first, rest)) = points.split_first() else {
            return Ok(());
        };
        let a = self.v3(*first);
        for pair in rest.windows(2) {
            let [b, c] = *pair else { continue };
            let solid = Solid::triangle(a, self.v3(b), self.v3(c));
            self.put(EntityType::Solid(solid), Ink::Dim, owner)?;
        }
        Ok(())
    }

    pub(super) fn wipeout(&mut self, points: &[P2], owner: Option<Handle>) -> Made<()> {
        let mut verts: Vec<Vector2> = points.iter().map(|p| self.v2(*p)).collect();
        if let (Some(first), Some(last)) = (verts.first(), verts.last())
            && (first.x - last.x).hypot(first.y - last.y) < 1e-9
        {
            verts.pop();
        }
        if verts.len() < 3 {
            return Ok(());
        }
        let (mut min_x, mut max_x) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY);
        for v in &verts {
            min_x = min_x.min(v.x);
            max_x = max_x.max(v.x);
            min_y = min_y.min(v.y);
            max_y = max_y.max(v.y);
        }
        if max_x - min_x <= 1e-9 || max_y - min_y <= 1e-9 {
            return Ok(());
        }
        if self.doc.wipeout_frame() != 0 {
            self.doc.set_wipeout_frame(0);
        }
        let wipeout = Wipeout::polygonal(&verts, 0.0);
        self.put(EntityType::Wipeout(wipeout), Ink::Dim, owner)
            .map(|_| ())
    }

    pub(super) fn lead(
        &mut self,
        lead: &Lead,
        owner: Option<Handle>,
        to: Option<(Handle, LeaderCreationType)>,
    ) -> Made<()> {
        let points = lead.points.iter().map(|p| self.v3(*p)).collect();
        let mut leader = Leader::from_vertices(points);
        leader.creation_type = LeaderCreationType::NoAnnotation;
        leader.text_height = TEXT * self.size;
        leader.arrow_enabled = lead.arrow > 0.0;
        if lead.arrow > 0.0 {
            leader.arrow_size = lead.arrow * self.size;
            if (lead.arrow - self.doc.header.dim_arrow_size).abs() > 1e-6 {
                leader
                    .common
                    .extended_data
                    .upsert_record(leader_arrow_xdata(lead.arrow));
            }
        }
        (if lead.dot { DOTTED } else { STYLE }).clone_into(&mut leader.dimension_style);
        if let Some((handle, kind)) = to {
            leader.creation_type = kind;
            leader.annotation_handle = handle;
        }
        let made = self.put(EntityType::Leader(leader), Ink::Dim, owner)?;
        if let Some((handle, _)) = to {
            react(&mut self.doc, handle, made);
        }
        Ok(())
    }
}
