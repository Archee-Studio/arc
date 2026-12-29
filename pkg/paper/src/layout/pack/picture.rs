pub(crate) use crate::ink::flat::bounds;
use crate::layout::pack::{Pack, View};

const PICTURE: f64 = 0.7;

impl Pack<'_> {
    fn across(&self, view: &View, scale: f64) -> f64 {
        let own = bounds(&self.frame(view, scale).strokes(&view.strokes));
        own.map_or(0.0, |own| own.low.to(own.high))
    }

    pub(crate) fn picture(&self, index: usize, scale: f64) -> f64 {
        let flat = self.views.iter().filter(|view| view.name != "iso");
        let main = flat
            .map(|view| self.across(view, scale))
            .fold(0.0, f64::max);
        let own = self
            .views
            .get(index)
            .map_or(0.0, |view| self.across(view, scale));
        if main > 0.0 && own > 0.0 {
            (PICTURE * main / own).min(1.0)
        } else {
            1.0
        }
    }
}
