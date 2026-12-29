use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use acadrust::entities::{
    BoundaryEdge, BoundaryPath, HatchPattern, HatchPatternLine, HatchPatternType, PolylineEdge,
};
use acadrust::{EntityType, Handle, Vector2};

use crate::codec::dxf::{Made, Writer, react};
pub(crate) use crate::ink::flat::{Ink, P2, bows};
pub(crate) use crate::ink::paper::Hatch;

impl Writer {
    pub(crate) fn hatch(&mut self, hatch: &Hatch) -> Made<()> {
        let gap = hatch.gap * self.size;
        let origin = self.flat(hatch.origin);
        let mut fill = if hatch.gap.is_finite()
            && hatch.gap > 0.0
            && gap.is_finite()
            && hatch.turn.is_finite()
        {
            lined(hatch, gap, origin)
        } else {
            acadrust::entities::Hatch::solid()
        };
        fill.is_associative = true;
        fill.pixel_size = 0.01 * self.size;
        let mut held: Vec<Handle> = Vec::new();
        for points in &hatch.loops {
            let points: Vec<(P2, f64)> = points
                .iter()
                .map(|(p, b)| (self.flat(*p), if b.is_finite() { *b } else { 0.0 }))
                .collect();
            let mut edge = PolylineEdge {
                vertices: Vec::new(),
                is_closed: true,
            };
            for (p, bulge) in &points {
                edge.add_vertex(Vector2::new(p.x, p.y), *bulge);
            }
            let round: Vec<(P2, f64)> = points.iter().chain(points.first()).copied().collect();
            let mut path = BoundaryPath::external();
            path.flags.set_derived(true);
            for piece in bows(&round) {
                match self.grid.under(piece.at(0.5)) {
                    Some(handle) if !path.boundary_handles.contains(&handle) => {
                        path.add_boundary_handle(handle);
                    }
                    Some(_) => {}
                    None => fill.is_associative = false,
                }
            }
            held.extend(&path.boundary_handles);
            path.add_edge(BoundaryEdge::Polyline(edge));
            fill.add_path(path);
        }
        if !fill.is_associative {
            held.clear();
            for path in &mut fill.paths {
                path.boundary_handles.clear();
            }
        }
        let handle = self.put(EntityType::Hatch(Box::new(fill)), Ink::Hatch, None)?;
        if let Some((at, _)) = hatch.loops.first().and_then(|points| points.first()) {
            self.held.faces.push((handle, *at));
        }
        for source in held {
            react(&mut self.doc, source, handle);
        }
        Ok(())
    }
}

fn lined(hatch: &Hatch, gap: f64, origin: P2) -> acadrust::entities::Hatch {
    let shift = hatch.shift(gap);
    let off = |angle: f64| Vector2::new(-gap * angle.sin(), gap * angle.cos());
    let base = |angle: f64| {
        let up = P2::new(-angle.sin(), angle.cos());
        Vector2::new(origin.x + shift * up.x, origin.y + shift * up.y)
    };
    let mut lines = vec![HatchPatternLine {
        angle: hatch.turn,
        base_point: base(hatch.turn),
        offset: off(hatch.turn),
        dash_lengths: Vec::new(),
    }];
    let name = if hatch.cross {
        let turn2 = hatch.turn + FRAC_PI_2;
        lines.push(HatchPatternLine {
            angle: turn2,
            base_point: base(turn2),
            offset: off(turn2),
            dash_lengths: Vec::new(),
        });
        "ANSI37"
    } else {
        "ANSI31"
    };
    let mut fill = acadrust::entities::Hatch::with_pattern(HatchPattern {
        name: name.to_owned(),
        description: String::new(),
        lines,
    });
    fill.pattern_type = HatchPatternType::Predefined;
    fill.pattern_angle = hatch.turn - FRAC_PI_4;
    fill.pattern_scale = gap / 3.175;
    fill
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
