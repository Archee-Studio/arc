use acadrust::CadDocument;
use acadrust::entities::{Dimension, EntityType, Spline};
use acadrust::types::{Transform, Vector3};
use arc_cad::{P2, Path2};

use super::{Pen, plain};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    Along(f64),
    Radius,
    Diameter,
    Angle,
    Arc,
}

#[derive(Clone, Debug)]
pub(crate) struct Mark {
    pub(crate) text: String,
    pub(crate) value: f64,
    pub(crate) kind: Kind,
    pub(crate) spots: Vec<P2>,
    pub(crate) at: P2,
    pub(crate) line: Option<P2>,
}

#[derive(Clone, Debug)]
pub(crate) struct Lead {
    pub(crate) tip: P2,
    pub(crate) end: P2,
    pub(crate) knee: P2,
    pub(crate) text: Option<String>,
}

const STEPS: u32 = 64;

fn bent(spline: &Spline) -> Vec<Vector3> {
    let degree = usize::try_from(spline.degree).unwrap_or(0);
    let count = spline.control_points.len();
    let knots = &spline.knots;
    if degree == 0 || count <= degree || knots.len() < count + degree + 1 {
        return spline.fit_points.clone();
    }
    let knot = |index: usize| knots.get(index).copied().unwrap_or(0.0);
    let (low, high) = (knot(degree), knot(count));
    let weight = |index: usize| {
        spline
            .weights
            .get(index)
            .copied()
            .filter(|w| w.is_finite() && *w > 0.0)
            .unwrap_or(1.0)
    };
    let point = |t: f64| {
        let span = (degree..count)
            .rev()
            .find(|index| knot(*index) <= t && knot(*index) < knot(index + 1))
            .unwrap_or(degree);
        let mut row: Vec<(Vector3, f64)> = (span - degree..=span)
            .map(|index| {
                let w = weight(index);
                let p = spline.control_points.get(index).copied();
                (p.unwrap_or(Vector3::ZERO) * w, w)
            })
            .collect();
        for level in 1..=degree {
            for slot in (level..=degree).rev() {
                let left = span - degree + slot;
                let (from, to) = (knot(left), knot(left + degree + 1 - level));
                let share = if to > from {
                    (t - from) / (to - from)
                } else {
                    0.0
                };
                let Some((a, b)) = row.get(slot - 1).copied().zip(row.get(slot).copied()) else {
                    continue;
                };
                if let Some(own) = row.get_mut(slot) {
                    *own = (
                        a.0 * (1.0 - share) + b.0 * share,
                        a.1.mul_add(1.0 - share, b.1 * share),
                    );
                }
            }
        }
        row.last().map_or(Vector3::ZERO, |(p, w)| {
            if w.is_finite() && w.abs() > 1e-12 {
                *p * (1.0 / w)
            } else {
                Vector3::ZERO
            }
        })
    };
    (0..=STEPS)
        .map(|step| point((high - low).mul_add(f64::from(step) / f64::from(STEPS), low)))
        .collect()
}

pub(crate) fn stretch(doc: &CadDocument, style: &str) -> f64 {
    doc.dim_styles
        .iter()
        .find(|own| own.name.eq_ignore_ascii_case(style))
        .map(|own| own.dimlfac.abs())
        .filter(|factor| *factor > 1e-9)
        .unwrap_or(1.0)
}

pub(crate) fn shape(dim: &Dimension, spot: impl Fn(Vector3) -> P2) -> Option<(Kind, Vec<P2>)> {
    Some(match dim {
        Dimension::Linear(own) => (
            Kind::Along(own.rotation),
            vec![spot(own.first_point), spot(own.second_point)],
        ),
        Dimension::Aligned(own) => {
            let (a, b) = (spot(own.first_point), spot(own.second_point));
            (Kind::Along((b.y - a.y).atan2(b.x - a.x)), vec![a, b])
        }
        Dimension::Radius(own) => (
            Kind::Radius,
            vec![spot(own.angle_vertex), spot(own.definition_point)],
        ),
        Dimension::Diameter(own) => (
            Kind::Diameter,
            vec![spot(own.angle_vertex), spot(own.definition_point)],
        ),
        Dimension::Angular2Ln(own) => (
            Kind::Angle,
            vec![spot(own.second_point), spot(own.definition_point)],
        ),
        Dimension::Angular3Pt(own) => (
            Kind::Angle,
            vec![spot(own.first_point), spot(own.second_point)],
        ),
        Dimension::Arc(own) => (
            Kind::Arc,
            vec![
                spot(own.first_extension_point),
                spot(own.second_extension_point),
            ],
        ),
        _ => return None,
    })
}

pub(crate) fn worded(dim: &Dimension, kind: Kind, stretch: f64) -> String {
    let real = dim.measurement();
    let shown = if kind == Kind::Angle {
        real
    } else {
        real * stretch
    };
    let rounded = format!("{shown:.2}");
    let rounded = rounded.trim_end_matches('0').trim_end_matches('.');
    let auto = match kind {
        Kind::Radius => format!("R{rounded}"),
        Kind::Diameter => format!("\u{2300}{rounded}"),
        Kind::Angle => format!("{rounded}\u{b0}"),
        Kind::Arc => format!("\u{2312}{rounded}"),
        Kind::Along(_) => rounded.to_owned(),
    };
    match dim.base().text_override() {
        None | Some("") => auto,
        Some(text) if text.trim() == "<>" => auto,
        Some(text) => plain(&text.replace("<>", rounded)),
    }
}

impl Pen<'_> {
    pub(super) fn bend(&mut self, spline: &Spline, go: &Transform) {
        let points: Vec<P2> = bent(spline).into_iter().map(|p| self.spot(go, p)).collect();
        if points.len() > 1 {
            let ink = self.ink(&EntityType::Spline(spline.clone()));
            self.out.bends.push(arc_cad::Stroke {
                ink,
                path: Path2::Poly(points),
            });
        }
    }

    pub(super) fn mark(&mut self, dim: &Dimension, go: &Transform) {
        let spot = |p: Vector3| self.spot(go, p);
        let Some((kind, spots)) = shape(dim, spot) else {
            return;
        };
        let base = dim.base();
        let real = dim.measurement();
        let mark = Mark {
            text: worded(dim, kind, stretch(self.doc, &base.style_name)),
            value: if kind == Kind::Angle {
                real
            } else {
                real * self.size
            },
            kind,
            spots,
            at: spot(base.text_middle_point),
            line: match dim {
                Dimension::Linear(own) => Some(spot(own.definition_point)),
                Dimension::Aligned(own) => Some(spot(own.definition_point)),
                _ => None,
            },
        };
        self.out.marks.push(mark);
    }

    pub(super) fn lead(&mut self, entity: &EntityType, go: &Transform) {
        match entity {
            EntityType::Leader(lead) => {
                if let Some((tip, end)) = lead.vertices.first().zip(lead.vertices.last()) {
                    let shelf = lead
                        .vertices
                        .len()
                        .checked_sub(2)
                        .filter(|index| *index > 0);
                    let knee = shelf
                        .and_then(|index| lead.vertices.get(index))
                        .unwrap_or(end);
                    let lead = Lead {
                        tip: self.spot(go, *tip),
                        end: self.spot(go, *end),
                        knee: self.spot(go, *knee),
                        text: None,
                    };
                    self.out.leads.push(lead);
                }
            }
            EntityType::MultiLeader(lead) => {
                let text = plain(&lead.context.text_string);
                let end = self.spot(go, lead.context.text_location);
                let lines = lead
                    .context
                    .leader_roots
                    .iter()
                    .flat_map(|root| &root.lines);
                for tip in lines.filter_map(|line| line.points.first()) {
                    let lead = Lead {
                        tip: self.spot(go, *tip),
                        end,
                        knee: end,
                        text: (!text.is_empty()).then(|| text.clone()),
                    };
                    self.out.leads.push(lead);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rational_spline_with_zero_weights_produces_finite_points() {
        let spline = acadrust::entities::Spline {
            degree: 2,
            control_points: vec![
                Vector3::new(0.0, 0.0, 0.0),
                Vector3::new(5.0, 10.0, 0.0),
                Vector3::new(10.0, 0.0, 0.0),
            ],
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            weights: vec![0.0, 0.0, 0.0],
            ..acadrust::entities::Spline::default()
        };
        let pts = bent(&spline);
        assert!(!pts.is_empty());
        assert!(
            pts.iter()
                .all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
        );
    }
}
