use crate::plain::PlainError;

pub(crate) const MM_PER_METER: f64 = 1000.0;
const BORDER_LEFT_MM: f64 = 20.0;
const BORDER_OTHER_MM: f64 = 10.0;
const VIEW_GAP_MM: f64 = 18.0;
const CONTENT_PAD_MM: f64 = 10.0;
const TITLE_BLOCK_W_MM: f64 = 180.0;
const TITLE_BLOCK_H_MM: f64 = 36.0;
const TITLE_BLOCK_CLEAR_MM: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectionKind {
    FirstAngleIso,
    ThirdAngleAsme,
}

impl ProjectionKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FirstAngleIso => "FIRST ANGLE (ISO)",
            Self::ThirdAngleAsme => "THIRD ANGLE (ASME)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SheetSize {
    A4,
    A3,
    A2,
    A1,
    A0,
}

impl SheetSize {
    #[must_use]
    pub const fn dimensions_mm(self) -> (f64, f64) {
        match self {
            Self::A4 => (297.0, 210.0),
            Self::A3 => (420.0, 297.0),
            Self::A2 => (594.0, 420.0),
            Self::A1 => (841.0, 594.0),
            Self::A0 => (1189.0, 841.0),
        }
    }

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::A2 => "A2",
            Self::A1 => "A1",
            Self::A0 => "A0",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IsoScale {
    pub numer: u32,
    pub denom: u32,
}

impl IsoScale {
    #[must_use]
    pub fn factor(self) -> f64 {
        f64::from(self.numer) / f64::from(self.denom)
    }

    #[must_use]
    pub fn label(self) -> String {
        format!("{}:{}", self.numer, self.denom)
    }
}

const ISO_5455_SCALES: [IsoScale; 18] = [
    IsoScale {
        numer: 50,
        denom: 1,
    },
    IsoScale {
        numer: 20,
        denom: 1,
    },
    IsoScale {
        numer: 10,
        denom: 1,
    },
    IsoScale { numer: 5, denom: 1 },
    IsoScale { numer: 2, denom: 1 },
    IsoScale { numer: 1, denom: 1 },
    IsoScale { numer: 1, denom: 2 },
    IsoScale { numer: 1, denom: 5 },
    IsoScale {
        numer: 1,
        denom: 10,
    },
    IsoScale {
        numer: 1,
        denom: 20,
    },
    IsoScale {
        numer: 1,
        denom: 50,
    },
    IsoScale {
        numer: 1,
        denom: 100,
    },
    IsoScale {
        numer: 1,
        denom: 200,
    },
    IsoScale {
        numer: 1,
        denom: 500,
    },
    IsoScale {
        numer: 1,
        denom: 1000,
    },
    IsoScale {
        numer: 1,
        denom: 2000,
    },
    IsoScale {
        numer: 1,
        denom: 5000,
    },
    IsoScale {
        numer: 1,
        denom: 10000,
    },
];

pub fn pick_iso_scale(
    model_w_m: f64,
    model_h_m: f64,
    avail_w_mm: f64,
    avail_h_mm: f64,
) -> Result<IsoScale, PlainError> {
    if !model_w_m.is_finite() || model_w_m <= 0.0 {
        return Err(PlainError::InvalidDimension {
            name: "model_w_m",
            value: model_w_m,
        });
    }
    if !model_h_m.is_finite() || model_h_m <= 0.0 {
        return Err(PlainError::InvalidDimension {
            name: "model_h_m",
            value: model_h_m,
        });
    }
    if !avail_w_mm.is_finite() || avail_w_mm <= 0.0 {
        return Err(PlainError::InvalidDimension {
            name: "avail_w_mm",
            value: avail_w_mm,
        });
    }
    if !avail_h_mm.is_finite() || avail_h_mm <= 0.0 {
        return Err(PlainError::InvalidDimension {
            name: "avail_h_mm",
            value: avail_h_mm,
        });
    }

    let width_mm = model_w_m * MM_PER_METER;
    let height_mm = model_h_m * MM_PER_METER;
    if !width_mm.is_finite() {
        return Err(PlainError::InvalidDimension {
            name: "model_w_m",
            value: model_w_m,
        });
    }
    if !height_mm.is_finite() {
        return Err(PlainError::InvalidDimension {
            name: "model_h_m",
            value: model_h_m,
        });
    }

    for scale in ISO_5455_SCALES {
        let f = scale.factor();
        if width_mm * f <= avail_w_mm && height_mm * f <= avail_h_mm {
            return Ok(scale);
        }
    }

    Err(PlainError::ScaleOutOfRange {
        width_mm,
        height_mm,
        avail_w_mm,
        avail_h_mm,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect2D {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect2D {
    #[must_use]
    pub fn width(self) -> f64 {
        self.x1 - self.x0
    }

    #[must_use]
    pub fn height(self) -> f64 {
        self.y1 - self.y0
    }

    #[must_use]
    pub fn overlaps(self, other: Self) -> bool {
        self.x0 < other.x1 && self.x1 > other.x0 && self.y0 < other.y1 && self.y1 > other.y0
    }

    #[must_use]
    pub fn contains_rect(self, inner: Self) -> bool {
        inner.x0 >= self.x0 && inner.y0 >= self.y0 && inner.x1 <= self.x1 && inner.y1 <= self.y1
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TitleBlock {
    pub rect: Rect2D,
    pub title: String,
    pub standard_code: String,
    pub projection_label: String,
    pub sheet_code: String,
    pub scale_label: String,
    pub world_digest_hex: String,
}

pub(crate) fn compute_border_and_title(sheet: SheetSize) -> (Rect2D, Rect2D, Rect2D) {
    let (sheet_w, sheet_h) = sheet.dimensions_mm();
    let border = Rect2D {
        x0: BORDER_LEFT_MM,
        y0: BORDER_OTHER_MM,
        x1: sheet_w - BORDER_OTHER_MM,
        y1: sheet_h - BORDER_OTHER_MM,
    };
    let title_h = match sheet {
        SheetSize::A4 => 32.0,
        _ => TITLE_BLOCK_H_MM,
    };
    let title_rect = Rect2D {
        x0: border.x1 - TITLE_BLOCK_W_MM,
        y0: border.y0,
        x1: border.x1,
        y1: border.y0 + title_h,
    };
    let views_zone = Rect2D {
        x0: border.x0 + CONTENT_PAD_MM,
        y0: title_rect.y1 + TITLE_BLOCK_CLEAR_MM,
        x1: border.x1 - CONTENT_PAD_MM,
        y1: border.y1 - CONTENT_PAD_MM,
    };
    (border, title_rect, views_zone)
}

pub(crate) struct ViewExtents {
    pub(crate) front_w_m: f64,
    pub(crate) front_h_m: f64,
    pub(crate) top_w_m: f64,
    pub(crate) top_h_m: f64,
    pub(crate) left_w_m: f64,
    pub(crate) left_h_m: f64,
}

pub(crate) fn compute_three_view_boxes(
    zone: Rect2D,
    ext: ViewExtents,
    proj: ProjectionKind,
    sheet: SheetSize,
) -> Result<(IsoScale, Rect2D, Rect2D, Rect2D), PlainError> {
    let avail_w = zone.width() - VIEW_GAP_MM;
    let avail_h = zone.height() - VIEW_GAP_MM;
    if avail_w <= 0.0 || avail_h <= 0.0 {
        return Err(PlainError::LayoutOverlap {
            sheet: sheet.code(),
        });
    }

    let model_col_main_w = ext.front_w_m.max(ext.top_w_m);
    let model_row_main_h = ext.front_h_m.max(ext.left_h_m);
    let total_w_m = model_col_main_w + ext.left_w_m;
    let total_h_m = model_row_main_h + ext.top_h_m;

    let scale = pick_iso_scale(total_w_m, total_h_m, avail_w, avail_h)?;
    let s = scale.factor() * MM_PER_METER;

    let col_main_w = model_col_main_w * s;
    let col_side_w = ext.left_w_m * s;
    let row_main_h = model_row_main_h * s;
    let row_top_h = ext.top_h_m * s;

    let used_w = col_main_w + VIEW_GAP_MM + col_side_w;
    let used_h = row_main_h + VIEW_GAP_MM + row_top_h;
    let ox = zone.x0 + 0.5 * (zone.width() - used_w);
    let oy = zone.y0 + 0.5 * (zone.height() - used_h);

    let (front_box, top_box, left_box) = match proj {
        ProjectionKind::FirstAngleIso => {
            let top_row_y0 = oy + row_top_h + VIEW_GAP_MM;
            let front = Rect2D {
                x0: ox,
                y0: top_row_y0,
                x1: ox + col_main_w,
                y1: top_row_y0 + row_main_h,
            };
            let left = Rect2D {
                x0: ox + col_main_w + VIEW_GAP_MM,
                y0: top_row_y0,
                x1: ox + col_main_w + VIEW_GAP_MM + col_side_w,
                y1: top_row_y0 + row_main_h,
            };
            let top = Rect2D {
                x0: ox,
                y0: oy,
                x1: ox + col_main_w,
                y1: oy + row_top_h,
            };
            (front, top, left)
        }
        ProjectionKind::ThirdAngleAsme => {
            let right_col_x0 = ox + col_side_w + VIEW_GAP_MM;
            let top = Rect2D {
                x0: right_col_x0,
                y0: oy + row_main_h + VIEW_GAP_MM,
                x1: right_col_x0 + col_main_w,
                y1: oy + row_main_h + VIEW_GAP_MM + row_top_h,
            };
            let front = Rect2D {
                x0: right_col_x0,
                y0: oy,
                x1: right_col_x0 + col_main_w,
                y1: oy + row_main_h,
            };
            let left = Rect2D {
                x0: ox,
                y0: oy,
                x1: ox + col_side_w,
                y1: oy + row_main_h,
            };
            (front, top, left)
        }
    };

    if front_box.overlaps(top_box)
        || front_box.overlaps(left_box)
        || top_box.overlaps(left_box)
        || !zone.contains_rect(front_box)
        || !zone.contains_rect(top_box)
        || !zone.contains_rect(left_box)
    {
        return Err(PlainError::LayoutOverlap {
            sheet: sheet.code(),
        });
    }

    Ok((scale, front_box, top_box, left_box))
}
