use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

type Entry = GeomWithData<Rectangle<[f64; 2]>, usize>;

#[derive(Clone, Debug)]
pub struct SpatialIndex {
    tree: RTree<Entry>,
}

impl SpatialIndex {
    #[must_use]
    pub fn bulk_load(boxes: &[[f64; 4]]) -> Self {
        let entries: Vec<Entry> = boxes
            .iter()
            .enumerate()
            .filter_map(|(index, &[x0, y0, x1, y1])| {
                if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
                    return None;
                }
                let min_x = x0.min(x1);
                let min_y = y0.min(y1);
                let max_x = x0.max(x1);
                let max_y = y0.max(y1);
                Some(GeomWithData::new(
                    Rectangle::from_corners([min_x, min_y], [max_x, max_y]),
                    index,
                ))
            })
            .collect();
        Self {
            tree: RTree::bulk_load(entries),
        }
    }

    #[must_use]
    pub fn query_rect(&self, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<usize> {
        if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
            return Vec::new();
        }
        let envelope = AABB::from_corners([x0.min(x1), y0.min(y1)], [x0.max(x1), y0.max(y1)]);
        self.tree
            .locate_in_envelope_intersecting(envelope)
            .map(|entry| entry.data)
            .collect()
    }

    #[must_use]
    pub fn query_point(&self, x: f64, y: f64, radius: f64) -> Vec<usize> {
        if !(x.is_finite() && y.is_finite() && radius.is_finite()) || radius < 0.0 {
            return Vec::new();
        }
        self.query_rect(x - radius, y - radius, x + radius, y + radius)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.tree.size()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tree.size() == 0
    }
}

#[cfg(test)]
#[path = "spatial.test.rs"]
mod tests;
