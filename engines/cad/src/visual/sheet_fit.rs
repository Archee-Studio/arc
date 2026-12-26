use serde::Serialize;

use super::{round2, round3, usize_to_f64};

const ISO_SHEETS: [(&str, f64, f64); 5] = [
    ("A4", 297.0, 210.0),
    ("A3", 420.0, 297.0),
    ("A2", 594.0, 420.0),
    ("A1", 841.0, 594.0),
    ("A0", 1189.0, 841.0),
];

const PRIMARY_SCALES: [(&str, f64); 6] = [
    ("2:1", 2.0),
    ("1:1", 1.0),
    ("1:2", 0.5),
    ("1:2.5", 0.4),
    ("1:5", 0.2),
    ("1:10", 0.1),
];

const FALLBACK_SCALES: [(&str, f64); 4] = [
    ("5:1", 5.0),
    ("1:20", 0.05),
    ("1:50", 0.02),
    ("1:100", 0.01),
];

const VIEW_GAP_MM: f64 = 24.0;
const DIM_GUTTER_MM: f64 = 22.0;
const LEFT_MARGIN_MM: f64 = 20.0;
const OTHER_MARGIN_MM: f64 = 10.0;
const BOM_ROW_HEIGHT_MM: f64 = 7.5;
const BOM_HEAD_HEIGHT_MM: f64 = 9.0;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SheetFitRequest {
    pub extents_mm: [f64; 3],
    pub view_count: usize,
    pub has_bom: bool,
    pub bom_rows: usize,
    pub min_margin_frac: f64,
}

impl SheetFitRequest {
    #[must_use]
    pub const fn new(extents_mm: [f64; 3]) -> Self {
        Self {
            extents_mm,
            view_count: 3,
            has_bom: false,
            bom_rows: 0,
            min_margin_frac: 0.15,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SheetFitCandidate {
    pub sheet: &'static str,
    pub scale: f64,
    pub scale_label: String,
    pub margin_fraction: f64,
    pub legibility_score: f64,
    pub primary_scale: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SheetFitRecommendation {
    pub sheet: &'static str,
    pub sheet_size_mm: [f64; 2],
    pub scale: f64,
    pub scale_label: String,
    pub usable_size_mm: [f64; 2],
    pub drawing_footprint_mm: [f64; 2],
    pub margin_fraction: f64,
    pub title_block_mm: [f64; 2],
    pub bom_height_mm: f64,
    pub legibility_score: f64,
    pub meets_margin: bool,
    pub alternatives: Vec<SheetFitCandidate>,
}

fn title_block_size(sheet_name: &str) -> (f64, f64) {
    if sheet_name == "A4" {
        (140.0, 40.0)
    } else {
        (180.0, 56.0)
    }
}

fn bom_height(req: &SheetFitRequest) -> f64 {
    if !req.has_bom && req.bom_rows == 0 {
        return 0.0;
    }
    let rows = req.bom_rows.max(1);
    usize_to_f64(rows).mul_add(BOM_ROW_HEIGHT_MM, BOM_HEAD_HEIGHT_MM)
}

fn footprint_for_scale(extents: [f64; 3], view_count: usize, scale: f64) -> (f64, f64) {
    let [dx, dy, dz] = [
        extents[0].abs().max(1.0),
        extents[1].abs().max(1.0),
        extents[2].abs().max(1.0),
    ];
    let (raw_w, raw_h, gaps_x, gaps_y) = match view_count.clamp(1, 4) {
        1 => (dx, dz, 0.0, 0.0),
        2 => (dx, dz + dy, 0.0, VIEW_GAP_MM),
        3 => (dx + dy, dz + dy, VIEW_GAP_MM, VIEW_GAP_MM),
        _ => (
            dx + dy + dx.min(dy) * 0.6,
            dz + dy,
            VIEW_GAP_MM * 2.0,
            VIEW_GAP_MM,
        ),
    };
    (
        raw_w.mul_add(scale, gaps_x + DIM_GUTTER_MM * 2.0),
        raw_h.mul_add(scale, gaps_y + DIM_GUTTER_MM * 2.0),
    )
}

fn usable_space(sheet_name: &str, sheet_w: f64, sheet_h: f64, bom_h: f64) -> (f64, f64) {
    let (_tb_w, tb_h) = title_block_size(sheet_name);
    let inner_w = (sheet_w - LEFT_MARGIN_MM - OTHER_MARGIN_MM).max(1.0);
    let inner_h = (sheet_h - OTHER_MARGIN_MM * 2.0).max(1.0);
    let reserved_h = (tb_h + bom_h + 6.0).min(inner_h * 0.52);
    (inner_w, (inner_h - reserved_h).max(1.0))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScaleTier {
    Primary,
    Fallback,
}

fn score_candidate(
    sheet_idx: usize,
    scale: f64,
    fill_w: f64,
    fill_h: f64,
    margin_frac: f64,
    tier: ScaleTier,
) -> f64 {
    let max_fill = fill_w.max(fill_h);
    let fill_bonus = if (0.35..=0.78).contains(&max_fill) {
        30.0
    } else if max_fill < 0.35 {
        max_fill * 75.0
    } else {
        (1.0 - max_fill).max(0.0) * 100.0
    };
    let scale_score = (scale.log10() + 2.0).clamp(0.0, 4.0) * 14.0;
    let sheet_penalty = usize_to_f64(sheet_idx) * 3.5;
    let primary_bonus = if tier == ScaleTier::Primary {
        18.0
    } else {
        0.0
    };
    let margin_bonus = margin_frac.clamp(0.0, 0.5) * 20.0;
    fill_bonus + scale_score + primary_bonus + margin_bonus - sheet_penalty
}

struct Evaluated {
    sheet: &'static str,
    sheet_w: f64,
    sheet_h: f64,
    scale: f64,
    scale_label: String,
    usable: (f64, f64),
    footprint: (f64, f64),
    margin_frac: f64,
    tb: (f64, f64),
    legibility: f64,
    primary: bool,
    meets: bool,
}

#[must_use]
pub fn recommend_sheet_fit(req: &SheetFitRequest) -> SheetFitRecommendation {
    let min_margin = req.min_margin_frac.clamp(0.0, 0.6);
    let bom_h = bom_height(req);
    let scales = PRIMARY_SCALES
        .into_iter()
        .map(|(lbl, s)| (lbl, s, ScaleTier::Primary))
        .chain(
            FALLBACK_SCALES
                .into_iter()
                .map(|(lbl, s)| (lbl, s, ScaleTier::Fallback)),
        );

    let mut all = Vec::new();
    for (sheet_idx, &(sheet_name, sw, sh)) in ISO_SHEETS.iter().enumerate() {
        let tb = title_block_size(sheet_name);
        let usable = usable_space(sheet_name, sw, sh, bom_h);
        for (label, scale, tier) in scales.clone() {
            let fp = footprint_for_scale(req.extents_mm, req.view_count, scale);
            let fill_w = fp.0 / usable.0;
            let fill_h = fp.1 / usable.1;
            let margin_frac = (1.0 - fill_w).min(1.0 - fill_h);
            let meets = margin_frac >= min_margin - 1e-6;
            let legibility = score_candidate(sheet_idx, scale, fill_w, fill_h, margin_frac, tier);
            all.push(Evaluated {
                sheet: sheet_name,
                sheet_w: sw,
                sheet_h: sh,
                scale,
                scale_label: label.to_owned(),
                usable,
                footprint: fp,
                margin_frac,
                tb,
                legibility,
                primary: tier == ScaleTier::Primary,
                meets,
            });
        }
    }

    let mut passing: Vec<&Evaluated> = all.iter().filter(|c| c.meets).collect();
    passing.sort_by(|a, b| b.legibility.total_cmp(&a.legibility));
    let mut fallback: Vec<&Evaluated> = all.iter().collect();
    fallback.sort_by(|a, b| b.margin_frac.total_cmp(&a.margin_frac));

    let chosen = passing
        .first()
        .copied()
        .or_else(|| fallback.first().copied());
    let Some(best) = chosen else {
        return SheetFitRecommendation {
            sheet: "A0",
            sheet_size_mm: [1189.0, 841.0],
            scale: 0.1,
            scale_label: "1:10".to_owned(),
            usable_size_mm: [1159.0, 759.0],
            drawing_footprint_mm: [0.0, 0.0],
            margin_fraction: 1.0,
            title_block_mm: [180.0, 56.0],
            bom_height_mm: round2(bom_h),
            legibility_score: 0.0,
            meets_margin: true,
            alternatives: Vec::new(),
        };
    };

    let source_list = if passing.is_empty() {
        &fallback
    } else {
        &passing
    };
    let alternatives = source_list
        .iter()
        .skip(1)
        .take(4)
        .map(|c| SheetFitCandidate {
            sheet: c.sheet,
            scale: c.scale,
            scale_label: c.scale_label.clone(),
            margin_fraction: round3(c.margin_frac),
            legibility_score: round2(c.legibility),
            primary_scale: c.primary,
        })
        .collect();

    SheetFitRecommendation {
        sheet: best.sheet,
        sheet_size_mm: [best.sheet_w, best.sheet_h],
        scale: best.scale,
        scale_label: best.scale_label.clone(),
        usable_size_mm: [round2(best.usable.0), round2(best.usable.1)],
        drawing_footprint_mm: [round2(best.footprint.0), round2(best.footprint.1)],
        margin_fraction: round3(best.margin_frac),
        title_block_mm: [best.tb.0, best.tb.1],
        bom_height_mm: round2(bom_h),
        legibility_score: round2(best.legibility),
        meets_margin: best.meets,
        alternatives,
    }
}
