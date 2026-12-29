use std::f64::consts::TAU;

use crate::Drawing;
use crate::error::PaperError;
use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::ink::paper::{ARROW, Anchor, Item, Lead, Sheet, TEXT, Words};
use crate::layout::lint_2d::{Lint2dPolicy, Lint2dReport, audit_sheet_2d};

const A4_MM: [f64; 2] = [297.0, 210.0];
const A3_MM: [f64; 2] = [420.0, 297.0];
const A2_MM: [f64; 2] = [594.0, 420.0];
const A1_MM: [f64; 2] = [841.0, 594.0];
const A0_MM: [f64; 2] = [1189.0, 841.0];
const LEADER_LABEL_GAP_MM: f64 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineInk {
    Outline,
    Thin,
    Center,
    Hidden,
    Hatch,
}

impl LineInk {
    const fn to_ink(self) -> Ink {
        match self {
            Self::Outline => Ink::Outline,
            Self::Thin => Ink::Thin,
            Self::Center => Ink::Center,
            Self::Hidden => Ink::Hidden,
            Self::Hatch => Ink::Hatch,
        }
    }
}

#[derive(Clone, Debug)]
pub struct NativeSheet2D {
    sheet: Sheet,
    notes: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<f64, PaperError> {
    if !value.is_finite() || value <= 0.0 {
        return Err(PaperError::Write(format!("{name} must be finite and positive")));
    }
    Ok(value)
}

fn finite(value: f64, name: &str) -> Result<f64, PaperError> {
    if !value.is_finite() {
        return Err(PaperError::Write(format!("{name} must be finite")));
    }
    Ok(value)
}

fn point(xy: [f64; 2], name: &str) -> Result<P2, PaperError> {
    let [x, y] = xy;
    if !x.is_finite() || !y.is_finite() {
        return Err(PaperError::Write(format!("{name} must have finite coordinates")));
    }
    Ok(P2::new(x, y))
}

fn points_vec(points: &[[f64; 2]], name: &str) -> Result<Vec<P2>, PaperError> {
    if points.len() < 2 {
        return Err(PaperError::Write(format!("{name} needs at least 2 points")));
    }
    points.iter().map(|xy| point(*xy, name)).collect()
}

fn rect_item(min: P2, max: P2, ink: Ink) -> Item {
    Item::Stroke(Stroke {
        ink,
        path: Path2::Poly(vec![
            min,
            P2::new(max.x, min.y),
            max,
            P2::new(min.x, max.y),
            min,
        ]),
    })
}

impl NativeSheet2D {
    pub fn new(width_mm: f64, height_mm: f64, scale: f64) -> Result<Self, PaperError> {
        let width = positive(width_mm, "width_mm")?;
        let height = positive(height_mm, "height_mm")?;
        let scale = positive(scale, "scale")?;
        let mut sheet = Sheet::blank(scale);
        sheet.width = width;
        sheet.height = height;
        Ok(Self {
            sheet,
            notes: Vec::new(),
        })
    }

    pub fn a4_landscape(scale: f64) -> Result<Self, PaperError> {
        let [w, h] = A4_MM;
        Self::new(w, h, scale)
    }

    pub fn a3_landscape(scale: f64) -> Result<Self, PaperError> {
        let [w, h] = A3_MM;
        Self::new(w, h, scale)
    }

    pub fn a2_landscape(scale: f64) -> Result<Self, PaperError> {
        let [w, h] = A2_MM;
        Self::new(w, h, scale)
    }

    pub fn a1_landscape(scale: f64) -> Result<Self, PaperError> {
        let [w, h] = A1_MM;
        Self::new(w, h, scale)
    }

    pub fn a0_landscape(scale: f64) -> Result<Self, PaperError> {
        let [w, h] = A0_MM;
        Self::new(w, h, scale)
    }

    pub fn add_line(&mut self, a: [f64; 2], b: [f64; 2], ink: LineInk) -> Result<&mut Self, PaperError> {
        let a = point(a, "line start")?;
        let b = point(b, "line end")?;
        self.sheet.items.push(Item::Stroke(Stroke {
            ink: ink.to_ink(),
            path: Path2::Line(a, b),
        }));
        Ok(self)
    }

    pub fn add_rect(&mut self, min: [f64; 2], max: [f64; 2], ink: LineInk) -> Result<&mut Self, PaperError> {
        let min = point(min, "rect min")?;
        let max = point(max, "rect max")?;
        if max.x <= min.x || max.y <= min.y {
            return Err(PaperError::Write("rect max must exceed min on both axes".to_owned()));
        }
        self.sheet.items.push(rect_item(min, max, ink.to_ink()));
        Ok(self)
    }

    pub fn add_circle(&mut self, center: [f64; 2], radius: f64, ink: LineInk) -> Result<&mut Self, PaperError> {
        let center = point(center, "circle center")?;
        let radius = positive(radius, "circle radius")?;
        self.sheet.items.push(Item::Stroke(Stroke {
            ink: ink.to_ink(),
            path: Path2::Arc {
                center,
                radius,
                from: 0.0,
                sweep: TAU,
            },
        }));
        Ok(self)
    }

    pub fn add_arc(
        &mut self,
        center: [f64; 2],
        radius: f64,
        from_rad: f64,
        sweep_rad: f64,
        ink: LineInk,
    ) -> Result<&mut Self, PaperError> {
        let center = point(center, "arc center")?;
        let radius = positive(radius, "arc radius")?;
        let from = finite(from_rad, "arc from_rad")?;
        let sweep = finite(sweep_rad, "arc sweep_rad")?;
        if sweep == 0.0 {
            return Err(PaperError::Write("arc sweep_rad must be non-zero".to_owned()));
        }
        self.sheet.items.push(Item::Stroke(Stroke {
            ink: ink.to_ink(),
            path: Path2::Arc {
                center,
                radius,
                from,
                sweep,
            },
        }));
        Ok(self)
    }

    pub fn add_polyline(
        &mut self,
        points: &[[f64; 2]],
        closed: bool,
        ink: LineInk,
    ) -> Result<&mut Self, PaperError> {
        let mut pts = points_vec(points, "polyline")?;
        if closed
            && let (Some(&first), Some(&last)) = (pts.first(), pts.last())
            && first != last
        {
            pts.push(first);
        }
        self.sheet.items.push(Item::Stroke(Stroke {
            ink: ink.to_ink(),
            path: Path2::Poly(pts),
        }));
        Ok(self)
    }

    pub fn add_text(&mut self, at: [f64; 2], text: &str, height_mm: f64) -> Result<&mut Self, PaperError> {
        let at = point(at, "text position")?;
        let height = positive(height_mm, "text height_mm")?;
        self.sheet.items.push(Item::Words(Words {
            at,
            text: text.to_owned(),
            height,
            turn: 0.0,
            anchor: Anchor::Left,
            ink: Ink::Text,
        }));
        Ok(self)
    }

    pub fn add_leader(&mut self, points: &[[f64; 2]], label: &str) -> Result<&mut Self, PaperError> {
        let pts = points_vec(points, "leader")?;
        let label_at = match pts.as_slice() {
            [.., prev, tail] if !label.trim().is_empty() => {
                let left = tail.x < prev.x;
                let dx = if left {
                    -LEADER_LABEL_GAP_MM
                } else {
                    LEADER_LABEL_GAP_MM
                };
                let anchor = if left { Anchor::Right } else { Anchor::Left };
                Some((P2::new(tail.x + dx, tail.y - TEXT * 0.35), anchor))
            }
            _ => None,
        };
        self.sheet.items.push(Item::Lead(Lead {
            points: pts,
            dot: false,
            arrow: ARROW,
        }));
        if let Some((at, anchor)) = label_at {
            self.sheet.items.push(Item::Words(Words {
                at,
                text: label.to_owned(),
                height: TEXT,
                turn: 0.0,
                anchor,
                ink: Ink::Dim,
            }));
        }
        Ok(self)
    }

    pub fn add_border(&mut self, margin_mm: f64) -> Result<&mut Self, PaperError> {
        let margin = finite(margin_mm, "border margin_mm")?;
        if margin < 0.0 || 2.0 * margin >= self.sheet.width || 2.0 * margin >= self.sheet.height {
            return Err(PaperError::Write("border margin_mm must fit inside sheet".to_owned()));
        }
        let min = P2::new(margin, margin);
        let max = P2::new(self.sheet.width - margin, self.sheet.height - margin);
        self.sheet.items.push(rect_item(min, max, Ink::Frame));
        Ok(self)
    }

    #[must_use]
    pub fn item_count(&self) -> usize {
        self.sheet.items.len()
    }

    #[must_use]
    pub fn lint_2d(&self, policy: &Lint2dPolicy) -> Lint2dReport {
        audit_sheet_2d(&self.sheet, policy)
    }

    #[must_use]
    pub fn finish(self) -> Drawing {
        Drawing {
            sheet: self.sheet,
            notes: self.notes,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::{LineInk, NativeSheet2D};
    use crate::CadaverEngine;
    use crate::DrawingEngine;
    use crate::codec::DrawingFormat;
    use crate::error::PaperError;
    use crate::layout::lint_2d::Lint2dPolicy;

    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dwg_path() -> Result<(PathBuf, PathBuf), PaperError> {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("arc-native-2d-{}-{seq}", std::process::id()));
        fs::create_dir_all(&dir).map_err(|err| PaperError::Write(err.to_string()))?;
        let file = dir.join("plate.dwg");
        Ok((dir, file))
    }

    fn build_plate() -> Result<NativeSheet2D, PaperError> {
        let mut sheet = NativeSheet2D::a3_landscape(1.0)?;
        sheet
            .add_border(10.0)?
            .add_rect([110.0, 90.0], [310.0, 210.0], LineInk::Outline)?
            .add_arc([210.0, 150.0], 22.0, 0.0, FRAC_PI_2, LineInk::Thin)?
            .add_polyline(&[[120.0, 100.0], [140.0, 100.0], [140.0, 115.0]], true, LineInk::Hidden)?;
        for [cx, cy] in [[135.0, 115.0], [285.0, 115.0], [135.0, 185.0], [285.0, 185.0]] {
            sheet
                .add_circle([cx, cy], 8.0, LineInk::Outline)?
                .add_line([cx - 12.0, cy], [cx + 12.0, cy], LineInk::Center)?
                .add_line([cx, cy - 12.0], [cx, cy + 12.0], LineInk::Center)?;
        }
        sheet
            .add_leader(&[[293.0, 185.0], [322.0, 208.0], [352.0, 208.0]], "4x DIA 16 THRU")?
            .add_text([24.0, 26.0], "MOUNTING PLATE - REV A", 5.0)?;
        Ok(sheet)
    }

    #[test]
    fn plate_lints_and_exports_svg_dxf_and_dwg() -> Result<(), PaperError> {
        let sheet = build_plate()?;
        if sheet.item_count() == 0 {
            return Err(PaperError::Write("expected non-empty sheet".to_owned()));
        }
        let policy = Lint2dPolicy {
            border_margin_mm: 10.0,
            ..Lint2dPolicy::default()
        };
        let report = sheet.lint_2d(&policy);
        if !report.passed || report.text_overlaps != 0 || report.leader_crossings != 0 {
            return Err(PaperError::Write(format!("lint_2d failed: {report:?}")));
        }
        let drawing = sheet.finish();
        if !drawing.svg().contains("<svg") {
            return Err(PaperError::Write("svg output missing <svg".to_owned()));
        }
        let dxf = drawing.dxf()?;
        if dxf.is_empty() {
            return Err(PaperError::Write("dxf output is empty".to_owned()));
        }
        let Some(cli) = CadaverEngine::detect() else {
            return Ok(());
        };
        let dwg = drawing.dwg(DrawingFormat::DwgR2018)?;
        if dwg.get(..6) != Some(b"AC1032".as_slice()) {
            return Err(PaperError::Write("expected AC1032 DWG header".to_owned()));
        }
        let (dir, path) = temp_dwg_path()?;
        let write_res = fs::write(&path, &dwg).map_err(|err| PaperError::Write(err.to_string()));
        let check_res = write_res.and_then(|()| cli.audit(&path));
        let _removed = fs::remove_dir_all(&dir);
        let audit = check_res?;
        if !audit.passed || audit.errors != 0 {
            return Err(PaperError::Write(format!("cadaver audit failed: {audit:?}")));
        }
        Ok(())
    }

    #[test]
    fn rejects_invalid_geometry_and_sheet_sizes() -> Result<(), PaperError> {
        if NativeSheet2D::new(f64::NAN, 100.0, 1.0).is_ok()
            || NativeSheet2D::a4_landscape(0.0).is_ok()
            || NativeSheet2D::a2_landscape(-1.0).is_ok()
        {
            return Err(PaperError::Write("expected invalid sheet size error".to_owned()));
        }
        let mut sheet = NativeSheet2D::a1_landscape(1.0)?;
        let _a0 = NativeSheet2D::a0_landscape(1.0)?;
        if sheet.add_line([f64::INFINITY, 0.0], [10.0, 10.0], LineInk::Outline).is_ok()
            || sheet.add_circle([50.0, 50.0], -5.0, LineInk::Outline).is_ok()
            || sheet.add_circle([50.0, 50.0], 0.0, LineInk::Outline).is_ok()
            || sheet.add_arc([50.0, 50.0], 10.0, f64::NAN, 1.0, LineInk::Thin).is_ok()
            || sheet.add_polyline(&[[0.0, 0.0]], false, LineInk::Outline).is_ok()
            || sheet.add_rect([10.0, 10.0], [10.0, 20.0], LineInk::Outline).is_ok()
            || sheet.add_text([10.0, 10.0], "BAD", 0.0).is_ok()
            || sheet.add_border(-1.0).is_ok()
            || sheet.add_leader(&[[0.0, 0.0]], "BAD").is_ok()
        {
            return Err(PaperError::Write("expected invalid geometry error".to_owned()));
        }
        Ok(())
    }
}
