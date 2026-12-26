use serde::{Deserialize, Serialize};

use crate::CamError;

const EPS: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NestPart {
    pub id: String,
    pub width_mm: f64,
    pub height_mm: f64,
    pub quantity: u32,
    pub allow_rotate_90: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetStock {
    pub width_mm: f64,
    pub height_mm: f64,
    pub margin_mm: f64,
    pub kerf_mm: f64,
}

impl SheetStock {
    #[must_use]
    pub const fn standard_1220x2440(margin_mm: f64, kerf_mm: f64) -> Self {
        Self {
            width_mm: 1220.0,
            height_mm: 2440.0,
            margin_mm,
            kerf_mm,
        }
    }

    pub fn validate(&self) -> Result<(), CamError> {
        check_positive("sheet width_mm", self.width_mm)?;
        check_positive("sheet height_mm", self.height_mm)?;
        check_non_negative("sheet margin_mm", self.margin_mm)?;
        check_non_negative("sheet kerf_mm", self.kerf_mm)?;
        let usable_w = self.width_mm - 2.0 * self.margin_mm;
        let usable_h = self.height_mm - 2.0 * self.margin_mm;
        if usable_w <= EPS || usable_h <= EPS {
            return Err(CamError::StockEnvelope);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlacedBlank {
    pub id: String,
    pub instance: u32,
    pub sheet_index: usize,
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub rotated_90: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NestPlan {
    pub sheet_count: usize,
    pub placements: Vec<PlacedBlank>,
    pub utilization_pct: f64,
    pub unplaced: Vec<String>,
    pub svg: String,
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    fn contains(self, inner: Self) -> bool {
        inner.x >= self.x - EPS
            && inner.y >= self.y - EPS
            && inner.x + inner.w <= self.x + self.w + EPS
            && inner.y + inner.h <= self.y + self.h + EPS
    }

    fn intersects(self, other: Self) -> bool {
        other.x < self.x + self.w - EPS
            && other.x + other.w > self.x + EPS
            && other.y < self.y + self.h - EPS
            && other.y + other.h > self.y + EPS
    }
}

#[derive(Clone, Copy, Debug)]
struct Score {
    short_fit: f64,
    long_fit: f64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    rotated_90: bool,
}

impl Score {
    fn is_better_than(self, other: Self) -> bool {
        if (self.short_fit - other.short_fit).abs() > EPS {
            return self.short_fit < other.short_fit;
        }
        if (self.long_fit - other.long_fit).abs() > EPS {
            return self.long_fit < other.long_fit;
        }
        if (self.y - other.y).abs() > EPS {
            return self.y < other.y;
        }
        if (self.x - other.x).abs() > EPS {
            return self.x < other.x;
        }
        !self.rotated_90 && other.rotated_90
    }
}

struct ExpandedBlank {
    id: String,
    instance: u32,
    width_mm: f64,
    height_mm: f64,
    allow_rotate_90: bool,
}

struct SheetBin {
    free: Vec<Rect>,
}

impl SheetBin {
    fn new(stock: SheetStock) -> Self {
        let usable_w = stock.width_mm - 2.0 * stock.margin_mm + stock.kerf_mm;
        let usable_h = stock.height_mm - 2.0 * stock.margin_mm + stock.kerf_mm;
        Self {
            free: vec![Rect {
                x: stock.margin_mm,
                y: stock.margin_mm,
                w: usable_w,
                h: usable_h,
            }],
        }
    }

    fn best_fit(&self, blank: &ExpandedBlank, kerf_mm: f64) -> Option<Score> {
        let mut best: Option<Score> = None;
        let orientations: [(f64, f64, bool); 2] = [
            (blank.width_mm, blank.height_mm, false),
            (blank.height_mm, blank.width_mm, true),
        ];
        for (pw, ph, rotated_90) in orientations {
            if rotated_90
                && (!blank.allow_rotate_90 || (blank.width_mm - blank.height_mm).abs() <= EPS)
            {
                continue;
            }
            let rw = pw + kerf_mm;
            let rh = ph + kerf_mm;
            for &rect in &self.free {
                if rw <= rect.w + EPS && rh <= rect.h + EPS {
                    let rem_w = (rect.w - rw).max(0.0);
                    let rem_h = (rect.h - rh).max(0.0);
                    let candidate = Score {
                        short_fit: rem_w.min(rem_h),
                        long_fit: rem_w.max(rem_h),
                        x: rect.x,
                        y: rect.y,
                        width: pw,
                        height: ph,
                        rotated_90,
                    };
                    if best.is_none_or(|current| candidate.is_better_than(current)) {
                        best = Some(candidate);
                    }
                }
            }
        }
        best
    }

    fn place(&mut self, score: Score, kerf_mm: f64) {
        let placed = Rect {
            x: score.x,
            y: score.y,
            w: score.width + kerf_mm,
            h: score.height + kerf_mm,
        };
        let mut next = Vec::with_capacity(self.free.len().saturating_add(4));
        for &free in &self.free {
            if !free.intersects(placed) {
                next.push(free);
                continue;
            }
            split_free_rect(free, placed, &mut next);
        }
        prune_free_rects(&mut next);
        self.free = next;
    }
}

fn split_free_rect(free: Rect, placed: Rect, out: &mut Vec<Rect>) {
    if placed.x > free.x + EPS {
        let w = placed.x - free.x;
        if w > EPS && free.h > EPS {
            out.push(Rect {
                x: free.x,
                y: free.y,
                w,
                h: free.h,
            });
        }
    }
    let placed_right = placed.x + placed.w;
    let free_right = free.x + free.w;
    if placed_right < free_right - EPS {
        let w = free_right - placed_right;
        if w > EPS && free.h > EPS {
            out.push(Rect {
                x: placed_right,
                y: free.y,
                w,
                h: free.h,
            });
        }
    }
    if placed.y > free.y + EPS {
        let h = placed.y - free.y;
        if free.w > EPS && h > EPS {
            out.push(Rect {
                x: free.x,
                y: free.y,
                w: free.w,
                h,
            });
        }
    }
    let placed_top = placed.y + placed.h;
    let free_top = free.y + free.h;
    if placed_top < free_top - EPS {
        let h = free_top - placed_top;
        if free.w > EPS && h > EPS {
            out.push(Rect {
                x: free.x,
                y: placed_top,
                w: free.w,
                h,
            });
        }
    }
}

fn prune_free_rects(rects: &mut Vec<Rect>) {
    let mut keep = Vec::with_capacity(rects.len());
    for (i, &candidate) in rects.iter().enumerate() {
        let dominated = rects.iter().enumerate().any(|(j, &other)| {
            if i == j || !other.contains(candidate) {
                return false;
            }
            if candidate.contains(other) {
                j < i
            } else {
                true
            }
        });
        if !dominated {
            keep.push(candidate);
        }
    }
    *rects = keep;
}

fn check_positive(what: &'static str, value: f64) -> Result<(), CamError> {
    if !value.is_finite() {
        return Err(CamError::NotFinite { what, value });
    }
    if value <= 0.0 {
        return Err(CamError::NotPositive { what, value });
    }
    Ok(())
}

fn check_non_negative(what: &'static str, value: f64) -> Result<(), CamError> {
    if !value.is_finite() {
        return Err(CamError::NotFinite { what, value });
    }
    if value < 0.0 {
        return Err(CamError::Negative { what, value });
    }
    Ok(())
}

fn expand_and_sort(parts: &[NestPart]) -> Vec<ExpandedBlank> {
    let mut items = Vec::new();
    for part in parts {
        for instance in 0..part.quantity {
            items.push(ExpandedBlank {
                id: part.id.clone(),
                instance,
                width_mm: part.width_mm,
                height_mm: part.height_mm,
                allow_rotate_90: part.allow_rotate_90,
            });
        }
    }
    items.sort_by(|a, b| {
        let max_a = a.width_mm.max(a.height_mm);
        let max_b = b.width_mm.max(b.height_mm);
        let area_a = a.width_mm * a.height_mm;
        let area_b = b.width_mm * b.height_mm;
        max_b
            .total_cmp(&max_a)
            .then_with(|| area_b.total_cmp(&area_a))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.instance.cmp(&b.instance))
    });
    items
}

fn valid_blank(blank: &ExpandedBlank) -> bool {
    blank.width_mm.is_finite()
        && blank.height_mm.is_finite()
        && blank.width_mm > EPS
        && blank.height_mm > EPS
}

#[must_use]
pub fn nest_parts(parts: &[NestPart], stock: SheetStock) -> NestPlan {
    let items = expand_and_sort(parts);
    if stock.validate().is_err() {
        let unplaced = items.into_iter().map(|item| item.id).collect();
        return NestPlan {
            sheet_count: 0,
            placements: Vec::new(),
            utilization_pct: 0.0,
            unplaced,
            svg: render_nest_svg(0, &[], stock),
        };
    }

    let mut bins: Vec<SheetBin> = Vec::new();
    let mut placements: Vec<PlacedBlank> = Vec::new();
    let mut unplaced: Vec<String> = Vec::new();

    for blank in items {
        if !valid_blank(&blank) {
            unplaced.push(blank.id);
            continue;
        }
        let mut placed = false;
        for (sheet_index, bin) in bins.iter_mut().enumerate() {
            if let Some(score) = bin.best_fit(&blank, stock.kerf_mm) {
                bin.place(score, stock.kerf_mm);
                placements.push(PlacedBlank {
                    id: blank.id.clone(),
                    instance: blank.instance,
                    sheet_index,
                    x_mm: score.x,
                    y_mm: score.y,
                    width_mm: score.width,
                    height_mm: score.height,
                    rotated_90: score.rotated_90,
                });
                placed = true;
                break;
            }
        }
        if !placed {
            let mut bin = SheetBin::new(stock);
            if let Some(score) = bin.best_fit(&blank, stock.kerf_mm) {
                let sheet_index = bins.len();
                bin.place(score, stock.kerf_mm);
                bins.push(bin);
                placements.push(PlacedBlank {
                    id: blank.id,
                    instance: blank.instance,
                    sheet_index,
                    x_mm: score.x,
                    y_mm: score.y,
                    width_mm: score.width,
                    height_mm: score.height,
                    rotated_90: score.rotated_90,
                });
            } else {
                unplaced.push(blank.id);
            }
        }
    }

    let sheet_count = bins.len();
    let total_blank_area: f64 = placements.iter().map(|p| p.width_mm * p.height_mm).sum();
    let count_f64 = u32::try_from(sheet_count).map_or(0.0, f64::from);
    let total_sheet_area = count_f64 * stock.width_mm * stock.height_mm;
    let utilization_pct = if total_sheet_area > EPS {
        100.0 * total_blank_area / total_sheet_area
    } else {
        0.0
    };
    let svg = render_nest_svg(sheet_count, &placements, stock);

    NestPlan {
        sheet_count,
        placements,
        utilization_pct,
        unplaced,
        svg,
    }
}

pub fn verify_nest_plan(plan: &NestPlan, stock: SheetStock) -> Result<(), Vec<String>> {
    let mut issues = Vec::new();
    if let Err(err) = stock.validate() {
        issues.push(err.as_message());
        return Err(issues);
    }

    let min_x = stock.margin_mm;
    let min_y = stock.margin_mm;
    let max_x = stock.width_mm - stock.margin_mm;
    let max_y = stock.height_mm - stock.margin_mm;

    for blank in &plan.placements {
        if blank.sheet_index >= plan.sheet_count {
            issues.push(format!(
                "blank {}#{} references sheet {} beyond sheet_count {}",
                blank.id, blank.instance, blank.sheet_index, plan.sheet_count
            ));
        }
        if blank.x_mm < min_x - EPS
            || blank.y_mm < min_y - EPS
            || blank.x_mm + blank.width_mm > max_x + EPS
            || blank.y_mm + blank.height_mm > max_y + EPS
        {
            issues.push(format!(
                "blank {}#{} exceeds sheet {} usable bounds",
                blank.id, blank.instance, blank.sheet_index
            ));
        }
    }

    for (i, a) in plan.placements.iter().enumerate() {
        for b in plan.placements.iter().skip(i.saturating_add(1)) {
            if a.sheet_index != b.sheet_index {
                continue;
            }
            let gap_x = (a.x_mm - (b.x_mm + b.width_mm)).max(b.x_mm - (a.x_mm + a.width_mm));
            let gap_y = (a.y_mm - (b.y_mm + b.height_mm)).max(b.y_mm - (a.y_mm + a.height_mm));
            let sep = gap_x.max(gap_y);
            if sep < stock.kerf_mm - EPS {
                issues.push(format!(
                    "blanks {}#{} and {}#{} on sheet {} violate kerf spacing (gap {:.4} < {:.4})",
                    a.id, a.instance, b.id, b.instance, a.sheet_index, sep, stock.kerf_mm
                ));
            }
        }
    }

    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn render_nest_svg(sheet_count: usize, placements: &[PlacedBlank], stock: SheetStock) -> String {
    let gap = 80.0;
    let pad = 40.0;
    let sheets_f64 = u32::try_from(sheet_count.max(1)).map_or(1.0, f64::from);
    let view_w = pad * 2.0 + sheets_f64 * stock.width_mm + (sheets_f64 - 1.0) * gap;
    let view_h = pad * 2.0 + stock.height_mm;
    let palette = [
        "#cfe2f3", "#d9ead3", "#fce5cd", "#ead1dc", "#fff2cc", "#d0e0e3",
    ];

    let mut lines = Vec::new();
    lines.push(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {view_w:.1} {view_h:.1}\">"
    ));
    lines.push(format!(
        "  <rect x=\"0\" y=\"0\" width=\"{view_w:.1}\" height=\"{view_h:.1}\" fill=\"#f7f8fa\"/>"
    ));

    for sheet_idx in 0..sheet_count {
        let idx_f64 = u32::try_from(sheet_idx).map_or(0.0, f64::from);
        let ox = pad + idx_f64 * (stock.width_mm + gap);
        let oy = pad;
        let sheet_num = sheet_idx.saturating_add(1);
        lines.push(format!(
            "  <g id=\"sheet-{sheet_num}\" data-sheet=\"{sheet_idx}\">"
        ));
        lines.push(format!(
            "    <rect x=\"{ox:.2}\" y=\"{oy:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"#ffffff\" stroke=\"#1f2933\" stroke-width=\"2\"/>",
            stock.width_mm, stock.height_mm
        ));
        if stock.margin_mm > EPS {
            let uw = (stock.width_mm - 2.0 * stock.margin_mm).max(0.0);
            let uh = (stock.height_mm - 2.0 * stock.margin_mm).max(0.0);
            lines.push(format!(
                "    <rect x=\"{:.2}\" y=\"{:.2}\" width=\"{uw:.2}\" height=\"{uh:.2}\" fill=\"none\" stroke=\"#9aa5b1\" stroke-dasharray=\"10,6\" stroke-width=\"1\"/>",
                ox + stock.margin_mm,
                oy + stock.margin_mm
            ));
        }
        lines.push(format!(
            "    <text x=\"{:.2}\" y=\"{:.2}\" font-family=\"monospace\" font-size=\"24\" fill=\"#3e4c59\">Sheet {sheet_num}</text>",
            ox,
            oy - 10.0
        ));
        for (p_idx, blank) in placements
            .iter()
            .filter(|b| b.sheet_index == sheet_idx)
            .enumerate()
        {
            let fill = palette
                .get(p_idx % palette.len())
                .copied()
                .unwrap_or("#cfe2f3");
            let bx = ox + blank.x_mm;
            let by = oy + (stock.height_mm - blank.y_mm - blank.height_mm);
            let label = if blank.rotated_90 {
                format!("{} R", escape_xml(&blank.id))
            } else {
                escape_xml(&blank.id)
            };
            let cx = bx + blank.width_mm / 2.0;
            let cy = by + blank.height_mm / 2.0;
            let font_size = (blank.width_mm.min(blank.height_mm) * 0.22).clamp(10.0, 28.0);
            lines.push(format!(
                "    <rect x=\"{bx:.2}\" y=\"{by:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{fill}\" stroke=\"#243b53\" stroke-width=\"1.5\"/>",
                blank.width_mm, blank.height_mm
            ));
            lines.push(format!(
                "    <text x=\"{cx:.2}\" y=\"{cy:.2}\" font-family=\"monospace\" font-size=\"{font_size:.1}\" text-anchor=\"middle\" dominant-baseline=\"central\" fill=\"#102a43\">{label}</text>"
            ));
        }
        lines.push("  </g>".to_owned());
    }

    lines.push("</svg>".to_owned());
    lines.join("\n")
}
