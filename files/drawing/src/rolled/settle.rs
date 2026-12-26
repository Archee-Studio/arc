use super::Row;
use super::gather::Met;
use super::point::{Hit, Numbered, Seat};

pub(super) fn settle(hits: &mut [(&Numbered, Vec<Seat>)]) {
    let seats = || hits.iter().flat_map(|(_, seats)| seats);
    let owned: Vec<Row> = seats()
        .filter_map(|(_, hit)| match hit {
            Some(Hit::Section(row)) => Some(row.clone()),
            _ => None,
        })
        .collect();
    for (_, hit) in hits.iter_mut().flat_map(|(_, seats)| seats) {
        let Some(Hit::Beside(row)) = hit else {
            continue;
        };
        let held = |own: &&Row| {
            row.handles
                .first()
                .is_some_and(|top| own.handles.contains(top))
        };
        if let Some(own) = owned.iter().find(held) {
            *row = own.clone();
        }
    }
}

impl Row {
    pub(super) fn met(&self) -> Met {
        Met {
            edges: self.edges.clone(),
            axis: self.axis,
            ..Met::default()
        }
    }
}
