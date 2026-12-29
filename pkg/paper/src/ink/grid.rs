use serde::{Deserialize, Serialize};

use crate::ink::paper::Anchor;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Slot {
    pub(crate) row: usize,
    pub(crate) column: usize,
    pub(crate) down: usize,
    pub(crate) across: usize,
    pub(crate) text: String,
    pub(crate) height: f64,
    pub(crate) anchor: Anchor,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Grid {
    pub(crate) columns: Vec<f64>,
    pub(crate) rows: Vec<f64>,
    pub(crate) text: f64,
    pub(crate) slots: Vec<Slot>,
}
