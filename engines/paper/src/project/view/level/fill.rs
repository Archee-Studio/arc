use arc_kernel::solid::Body;

pub(crate) use crate::ink::flat::Stroke;
use crate::project::view::camera::Camera;
use crate::project::view::level::{LevelInk, Medium};
use crate::project::view::open::Piece;
use crate::project::view::sight::Plane;

pub(crate) struct FillJob {
    pub(crate) view: String,
    pub(crate) camera: Camera,
    pub(crate) plane: Option<Plane>,
    pub(crate) pieces: Vec<Piece>,
}

pub(crate) struct FillSet<'a> {
    media: Vec<Medium>,
    bodies: &'a [Body],
    ink: LevelInk,
    jobs: Vec<FillJob>,
}

impl<'a> FillSet<'a> {
    pub(crate) fn new(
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

    pub(crate) fn is_empty(&self) -> bool {
        self.media.is_empty() || self.jobs.is_empty()
    }

    pub(crate) fn draw(
        &self,
        view: &str,
        frame: &crate::layout::marks::Frame,
        items: &mut Vec<crate::ink::paper::Item>,
    ) {
        let extra = frame.strokes(&self.strokes(view, frame.scale));
        items.extend(extra.into_iter().map(crate::ink::paper::Item::Stroke));
    }

    pub(crate) fn strokes(&self, view: &str, scale: f64) -> Vec<Stroke> {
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
