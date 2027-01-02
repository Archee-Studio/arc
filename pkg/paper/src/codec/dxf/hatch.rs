use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use crate::codec::dxf::doc::{
    EntityKind, Handle, HatchEntity, HatchLine, HatchPath, LwVertex, Vec2,
};
use crate::codec::dxf::{Writer, react};
pub(crate) use crate::ink::flat::{Ink, P2, bows};
pub(crate) use crate::ink::paper::Hatch;

impl Writer {
    pub(crate) fn hatch(&mut self, hatch: &Hatch) {
        let gap = hatch.gap * self.size;
        let origin = self.flat(hatch.origin);
        let mut fill = if hatch.gap.is_finite()
            && hatch.gap > 0.0
            && gap.is_finite()
            && hatch.turn.is_finite()
        {
            lined(hatch, gap, origin)
        } else {
            HatchEntity {
                solid: true,
                pattern_name: "SOLID".to_owned(),
                pattern_angle_rad: 0.0,
                pattern_scale: 1.0,
                double: false,
                lines: Vec::new(),
                paths: Vec::new(),
                associative: true,
                pixel_size: 0.01 * self.size,
            }
        };
        fill.pixel_size = 0.01 * self.size;
        let mut held: Vec<Handle> = Vec::new();
        for points in &hatch.loops {
            let points: Vec<(P2, f64)> = points
                .iter()
                .map(|(p, b)| (self.flat(*p), if b.is_finite() { *b } else { 0.0 }))
                .collect();
            let vertices: Vec<LwVertex> = points
                .iter()
                .map(|(p, bulge)| LwVertex {
                    p: Vec2::new(p.x, p.y),
                    bulge: *bulge,
                })
                .collect();
            let round: Vec<(P2, f64)> = points.iter().chain(points.first()).copied().collect();
            let mut boundary_handles = Vec::new();
            for piece in bows(&round) {
                match self.grid.under(piece.at(0.5)) {
                    Some(handle) if !boundary_handles.contains(&handle) => {
                        boundary_handles.push(handle);
                    }
                    Some(_) => {}
                    None => fill.associative = false,
                }
            }
            held.extend(&boundary_handles);
            fill.paths.push(HatchPath {
                vertices,
                boundary_handles,
            });
        }
        if !fill.associative {
            held.clear();
            for path in &mut fill.paths {
                path.boundary_handles.clear();
            }
        }
        let handle = self.put(EntityKind::Hatch(Box::new(fill)), Ink::Hatch, None);
        if let Some((at, _)) = hatch.loops.first().and_then(|points| points.first()) {
            self.held.faces.push((handle, *at));
        }
        for source in held {
            react(&mut self.doc, source, handle);
        }
    }
}

fn lined(hatch: &Hatch, gap: f64, origin: P2) -> HatchEntity {
    let shift = hatch.shift(gap);
    let off = |angle: f64| Vec2::new(-gap * angle.sin(), gap * angle.cos());
    let base = |angle: f64| {
        let up = P2::new(-angle.sin(), angle.cos());
        Vec2::new(origin.x + shift * up.x, origin.y + shift * up.y)
    };
    let mut lines = vec![HatchLine {
        angle_rad: hatch.turn,
        base: base(hatch.turn),
        offset: off(hatch.turn),
    }];
    let name = if hatch.cross {
        let turn2 = hatch.turn + FRAC_PI_2;
        lines.push(HatchLine {
            angle_rad: turn2,
            base: base(turn2),
            offset: off(turn2),
        });
        "ANSI37"
    } else {
        "ANSI31"
    };
    HatchEntity {
        solid: false,
        pattern_name: name.to_owned(),
        pattern_angle_rad: hatch.turn - FRAC_PI_4,
        pattern_scale: gap / 3.175,
        double: false,
        lines,
        paths: Vec::new(),
        associative: true,
        pixel_size: 0.01,
    }
}

#[cfg(test)]
mod tests {
    use crate::codec::dxf::dxf;
    use crate::ink::flat::P2;
    use crate::ink::paper::{Hatch, Item, Sheet};

    #[test]
    fn dxf_rejects_non_positive_or_non_finite_scale_and_size() {
        for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(dxf(&Sheet::blank(scale)).is_err());
        }
        let mut sheet = Sheet::blank(1.0);
        sheet.width = 0.0;
        assert!(dxf(&sheet).is_err());
        sheet.width = f64::NAN;
        assert!(dxf(&sheet).is_err());
    }

    #[test]
    fn dxf_handles_non_finite_hatch_gap_as_solid() {
        let mut sheet = Sheet::blank(1.0);
        sheet.items.push(Item::Hatch(Hatch {
            loops: vec![vec![
                (P2::new(0.0, 0.0), 0.0),
                (P2::new(10.0, 0.0), 0.0),
                (P2::new(10.0, 10.0), 0.0),
                (P2::new(0.0, 10.0), 0.0),
            ]],
            turn: 0.5,
            gap: f64::INFINITY,
            cross: false,
            phase: 0.0,
            origin: P2::default(),
        }));
        let bytes = dxf(&sheet).unwrap_or_default();
        assert!(!bytes.is_empty());
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("\r\ninf\r\n"));
        assert!(!text.contains("\r\n-inf\r\n"));
        assert!(!text.contains("NaN"));
    }
}
