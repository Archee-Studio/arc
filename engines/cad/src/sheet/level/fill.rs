use arc_solid::{Body, Box3, V3};

use super::super::detail::sifted;
use super::{FINE, LevelInk, Medium, axis_span};
use crate::camera::Camera;
use crate::flat::{P2, Path2, Stroke};
use crate::sheet::open::Piece;
use crate::sight::Plane;

#[derive(Clone, Copy)]
pub(super) struct RoomSlab {
    u: V3,
    v: V3,
    u_lo: f64,
    u_hi: f64,
    v_lo: f64,
    v_hi: f64,
}

impl RoomSlab {
    pub(super) fn of(room: Box3, up: V3) -> Self {
        let seed = if up.x.abs() < 0.9 { V3::X } else { V3::Y };
        let u = up.cross(seed).unit();
        let v = up.cross(u).unit();
        let (u_lo, u_hi) = axis_span(room, u);
        let (v_lo, v_hi) = axis_span(room, v);
        Self {
            u,
            v,
            u_lo: u_lo - 1e-9,
            u_hi: u_hi + 1e-9,
            v_lo: v_lo - 1e-9,
            v_hi: v_hi + 1e-9,
        }
    }

    pub(super) fn holds(self, p: V3) -> bool {
        let (pu, pv) = (p.dot(self.u), p.dot(self.v));
        pu >= self.u_lo && pu <= self.u_hi && pv >= self.v_lo && pv <= self.v_hi
    }

    fn meets_box(self, box3: Box3) -> bool {
        let (bu_lo, bu_hi) = axis_span(box3, self.u);
        let (bv_lo, bv_hi) = axis_span(box3, self.v);
        bu_hi >= self.u_lo && bu_lo <= self.u_hi && bv_hi >= self.v_lo && bv_lo <= self.v_hi
    }
}

pub(super) fn merged_spans(a: P2, b: P2, free: &dyn Fn(P2) -> bool) -> Vec<(f64, f64)> {
    let mut spans: Vec<(f64, f64)> = sifted(&Path2::Line(a, b), FINE, free)
        .into_iter()
        .filter_map(|seg| match seg {
            Path2::Line(p, q) => {
                let (lo, hi) = (p.x.min(q.x), p.x.max(q.x));
                (hi - lo > 1e-3).then_some((lo, hi))
            }
            _ => None,
        })
        .collect();
    spans.sort_by(|x, y| x.0.total_cmp(&y.0));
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
    merged
}

pub(super) fn bodies_in_slab(
    bodies: &[Body],
    slab: RoomSlab,
    slice: Option<(V3, f64)>,
) -> Vec<&Body> {
    bodies
        .iter()
        .filter(|body| {
            let Some(bounds) = body.bounds() else {
                return true;
            };
            if !slab.meets_box(bounds) {
                return false;
            }
            match slice {
                Some((toward, depth)) => {
                    let (lo, hi) = axis_span(bounds, toward);
                    lo <= depth + 1e-3 && hi >= depth - 1e-3
                }
                None => true,
            }
        })
        .collect()
}

pub(in crate::sheet) struct FillJob {
    pub(in crate::sheet) view: String,
    pub(in crate::sheet) camera: Camera,
    pub(in crate::sheet) plane: Option<Plane>,
    pub(in crate::sheet) pieces: Vec<Piece>,
}

pub(in crate::sheet) struct FillSet<'a> {
    media: Vec<Medium>,
    bodies: &'a [Body],
    ink: LevelInk,
    jobs: Vec<FillJob>,
}

impl<'a> FillSet<'a> {
    pub(in crate::sheet) fn new(
        media: Vec<Medium>,
        bodies: &'a [Body],
        ink: LevelInk,
        jobs: Vec<FillJob>,
    ) -> Self {
        Self {
            media,
            bodies,
            ink,
            jobs,
        }
    }

    pub(in crate::sheet) fn is_empty(&self) -> bool {
        self.media.is_empty() || self.jobs.is_empty()
    }

    pub(in crate::sheet) fn draw(
        &self,
        view: &str,
        frame: &crate::marks::Frame,
        items: &mut Vec<crate::paper::Item>,
    ) {
        let extra = frame.strokes(&self.strokes(view, frame.scale));
        items.extend(extra.into_iter().map(crate::paper::Item::Stroke));
    }

    pub(in crate::sheet) fn strokes(&self, view: &str, scale: f64) -> Vec<Stroke> {
        if self.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for job in self.jobs.iter().filter(|job| job.view == view) {
            for m in self.media.iter().filter(|m| m.shows(view)) {
                if let Some(plane) = job.plane {
                    out.extend(m.section_rows(&job.camera, self.bodies, plane, scale, self.ink));
                } else {
                    out.extend(m.rows(&job.camera, self.bodies, &job.pieces, scale, self.ink));
                }
            }
        }
        out
    }
}
