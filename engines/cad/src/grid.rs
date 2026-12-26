use serde::{Deserialize, Serialize};

use crate::paper::Anchor;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    pub row: usize,
    pub column: usize,
    pub down: usize,
    pub across: usize,
    pub text: String,
    pub height: f64,
    pub anchor: Anchor,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grid {
    pub columns: Vec<f64>,
    pub rows: Vec<f64>,
    pub text: f64,
    pub slots: Vec<Slot>,
}
