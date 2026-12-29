pub(crate) mod anchor;
pub(crate) mod angle;
pub(crate) mod apart;
pub(crate) mod figure;
pub(crate) mod flat;
pub(crate) mod merge;
pub(crate) mod paper;
pub(crate) mod radius;
pub(crate) mod surface;
mod weld;

pub(crate) mod grid {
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
}

pub(crate) mod norm {
    pub(crate) const TEXT: f64 = 3.5;
    pub(crate) const GLYPH_DESC: f64 = 0.44;
    pub(crate) const GLYPH_ASC: f64 = 1.48;
    pub(crate) const ARROW: f64 = 3.0;
    pub(crate) const ROW: f64 = 10.0;
    pub(crate) const ROW_LEAST: f64 = 7.0;
    pub(crate) const ROWS: [f64; 4] = [ROW, 9.0, 8.0, ROW_LEAST];

    pub(crate) const HATCH: (f64, f64) = (3.2, 3.2 / 1.4);
    pub(crate) const HATCH_SOFT: f64 = 0.48;
    pub(crate) const HATCH_RING: f64 = 0.55;
    pub(crate) const HATCH_SMALL: f64 = 0.55;
    pub(crate) const SMALL_PATCH: f64 = 16.0;
    pub(crate) const SMALL_PART: f64 = 90.0;
    pub(crate) const SOLID: f64 = 1.0;
    pub(crate) const SOFT_SOLID: f64 = 1.5;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(crate) struct Number {
        pub(crate) size: f64,
        pub(crate) small: f64,
        pub(crate) under: f64,
        pub(crate) step: f64,
        pub(crate) widest: f64,
        pub(crate) least: f64,
        pub(crate) shelf: f64,
        pub(crate) gap: f64,
        pub(crate) circle: f64,
        pub(crate) touch: f64,
    }

    impl Number {
        pub(crate) const USUAL: Self = Self {
            size: 7.0,
            small: 5.0,
            under: 450.0,
            step: 30.0 / 7.0,
            widest: 45.0 / 7.0,
            least: 2.0,
            shelf: 12.0 / 7.0,
            gap: 1.5,
            circle: 8.0,
            touch: 0.0,
        };
    }
}
