pub const TEXT: f64 = 3.5;
pub(crate) const GLYPH_DESC: f64 = 0.44;
pub(crate) const GLYPH_ASC: f64 = 1.48;
pub(crate) const ARROW: f64 = 3.0;
pub(crate) const ROW: f64 = 10.0;
pub(crate) const ROW_LEAST: f64 = 7.0;
pub(crate) const ROWS: [f64; 4] = [ROW, 9.0, 8.0, ROW_LEAST];

pub(crate) const THICK: f64 = 0.5;
pub(crate) const THIN: f64 = 0.25;

pub(crate) const HATCH: (f64, f64) = (2.5, 2.5 / 1.4);
pub(crate) const HATCH_FINE: [(f64, f64); 2] = [(8.0, 0.48), (20.0, 0.72)];
pub(crate) const SOLID: f64 = 1.5;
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
    };
}
