use acadrust::CadDocument;
use acadrust::entities::{
    Arc, AttachmentPoint, Circle, DimensionType, Ellipse, Hatch, LwPolyline, Polyline2D, Solid,
    Spline, Text, TextHorizontalAlignment, TextVerticalAlignment,
};
use acadrust::types::{Color as Ink, Handle, LineWeight, Vector3};
use arc_geom::sheet::{Color, Curve, Fill, Layer, Mark, Run};

use super::super::code::{Face, Piece, Style};
use super::super::hatch::rings;

const SAGITTA: f64 = 0.02;
const DEFAULT_WEIGHT: i16 = 25;
const HATCH_FINE: f64 = std::f64::consts::PI / (320.0 * SAGITTA);

pub(super) const fn units(code: i16) -> &'static str {
    match code {
        1 => "in",
        2 => "ft",
        3 => "mi",
        4 => "mm",
        5 => "cm",
        6 => "m",
        7 => "km",
        8 => "µin",
        9 => "mil",
        10 => "yd",
        11 => "Å",
        12 => "nm",
        13 => "µm",
        14 => "dm",
        15 => "dam",
        16 => "hm",
        17 => "gm",
        18 => "au",
        19 => "ly",
        20 => "pc",
        21 => "us_ft",
        22 => "us_in",
        23 => "us_yd",
        24 => "us_mi",
        _ => "unitless",
    }
}

pub(super) fn hex(handle: Handle) -> String {
    format!("{:X}", handle.value())
}

pub(super) fn color(ink: &Ink) -> Option<Color> {
    match ink {
        Ink::ByLayer | Ink::None => None,
        Ink::ByBlock => Some(Color::Index(0)),
        Ink::Index(index) => Some(Color::Index(i16::from(*index))),
        Ink::Rgb { r, g, b } => Some(Color::Rgb([*r, *g, *b])),
    }
}

pub(super) fn weight(line: LineWeight) -> Option<i16> {
    match line {
        LineWeight::ByLayer => None,
        LineWeight::Default => Some(DEFAULT_WEIGHT),
        other => Some(other.value()),
    }
}

pub(super) fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("%%") {
        let (head, tail) = rest.split_at(at);
        out.push_str(head);
        let symbol = match tail.as_bytes().get(2).map(u8::to_ascii_lowercase) {
            Some(b'c') => Some('\u{d8}'),
            Some(b'd') => Some('\u{b0}'),
            Some(b'p') => Some('\u{b1}'),
            _ => None,
        };
        match symbol {
            Some(symbol) => {
                out.push(symbol);
                rest = tail.get(3..).unwrap_or_default();
            }
            None => {
                out.push_str("%%");
                rest = tail.get(2..).unwrap_or_default();
            }
        }
    }
    out.push_str(rest);
    out
}

pub(super) const fn flipped(normal: &Vector3) -> bool {
    normal.z < 0.0
}

pub(super) fn lw_poly(poly: &LwPolyline) -> Mark {
    let mirror = if flipped(&poly.normal) { -1.0 } else { 1.0 };
    Mark::Poly {
        points: poly
            .vertices
            .iter()
            .flat_map(|v| [mirror * v.location.x, v.location.y])
            .collect(),
        bulges: poly.vertices.iter().map(|v| mirror * v.bulge).collect(),
        closed: poly.is_closed,
    }
}

pub(super) fn round(circle: &Circle) -> Mark {
    let mirror = if flipped(&circle.normal) { -1.0 } else { 1.0 };
    Mark::Circle {
        centre: [mirror * circle.center.x, circle.center.y],
        radius: circle.radius,
    }
}

pub(super) fn bow(arc: &Arc) -> Mark {
    let (start, end) = (arc.start_angle.to_degrees(), arc.end_angle.to_degrees());
    if flipped(&arc.normal) {
        return Mark::Arc {
            centre: [-arc.center.x, arc.center.y],
            radius: arc.radius,
            angles: [180.0 - end, 180.0 - start],
        };
    }
    Mark::Arc {
        centre: [arc.center.x, arc.center.y],
        radius: arc.radius,
        angles: [start, end],
    }
}

pub(super) fn oval(ellipse: &Ellipse) -> Mark {
    let span = ellipse.end_parameter - ellipse.start_parameter;
    let full = (span - std::f64::consts::TAU).abs() < 1e-9 || span.abs() < 1e-12;
    let params = if flipped(&ellipse.normal) {
        [-ellipse.end_parameter, -ellipse.start_parameter]
    } else {
        [ellipse.start_parameter, ellipse.end_parameter]
    };
    Mark::Ellipse {
        centre: [ellipse.center.x, ellipse.center.y],
        major: [ellipse.major_axis.x, ellipse.major_axis.y],
        ratio: ellipse.minor_axis_ratio,
        params: (!full).then_some(params),
    }
}

pub(super) fn old_poly(poly: &Polyline2D) -> Mark {
    let mirror = if flipped(&poly.normal) { -1.0 } else { 1.0 };
    Mark::Poly {
        points: poly
            .vertices
            .iter()
            .flat_map(|v| [mirror * v.location.x, v.location.y])
            .collect(),
        bulges: poly.vertices.iter().map(|v| mirror * v.bulge).collect(),
        closed: poly.is_closed(),
    }
}

pub(super) fn filled(solid: &Solid) -> Mark {
    let mirror = if flipped(&solid.normal) { -1.0 } else { 1.0 };
    Mark::Solid(
        [
            solid.first_corner,
            solid.second_corner,
            solid.fourth_corner,
            solid.third_corner,
        ]
        .iter()
        .flat_map(|p| [mirror * p.x, p.y])
        .collect(),
    )
}

pub(super) fn curve(spline: &Spline) -> Curve {
    let control: Vec<f64> = spline
        .control_points
        .iter()
        .flat_map(|p| [p.x, p.y])
        .collect();
    let fit = if control.is_empty() {
        spline.fit_points.iter().flat_map(|p| [p.x, p.y]).collect()
    } else {
        Vec::new()
    };
    Curve {
        degree: spline.degree,
        knots: if control.is_empty() {
            Vec::new()
        } else {
            spline.knots.clone()
        },
        weights: if control.is_empty() {
            Vec::new()
        } else {
            spline.weights.clone()
        },
        closed: spline.flags.closed,
        control,
        fit,
    }
}

pub(super) fn attachment(point: AttachmentPoint) -> u8 {
    match point {
        AttachmentPoint::TopLeft => 1,
        AttachmentPoint::TopCenter => 2,
        AttachmentPoint::TopRight => 3,
        AttachmentPoint::MiddleLeft => 4,
        AttachmentPoint::MiddleCenter => 5,
        AttachmentPoint::MiddleRight => 6,
        AttachmentPoint::BottomLeft => 7,
        AttachmentPoint::BottomCenter => 8,
        AttachmentPoint::BottomRight => 9,
    }
}

pub(super) fn anchor(text: &Text) -> Option<u8> {
    let column = match text.horizontal_alignment {
        TextHorizontalAlignment::Aligned | TextHorizontalAlignment::Fit => return None,
        TextHorizontalAlignment::Middle => return Some(5),
        TextHorizontalAlignment::Left => 1,
        TextHorizontalAlignment::Center => 2,
        TextHorizontalAlignment::Right => 3,
    };
    let row = match text.vertical_alignment {
        TextVerticalAlignment::Top => 0,
        TextVerticalAlignment::Middle => 3,
        TextVerticalAlignment::Bottom | TextVerticalAlignment::Baseline => 6,
    };
    let baseline_left = text.horizontal_alignment == TextHorizontalAlignment::Left
        && text.vertical_alignment == TextVerticalAlignment::Baseline;
    (!baseline_left).then_some(row + column)
}

pub(super) const fn lettered(height: f64, face: Face) -> Style {
    Style {
        height,
        wide: 1.0,
        lean: 0.0,
        under: false,
        over: false,
        face,
    }
}

pub(super) fn spoken(pieces: &[Piece]) -> String {
    let mut out = String::new();
    for piece in pieces {
        match piece {
            Piece::Run(text, _) => out.push_str(text),
            Piece::Stack(upper, lower, _, _) => {
                out.push_str(upper);
                out.push('/');
                out.push_str(lower);
            }
            Piece::Break => out.push('\n'),
            Piece::Side(_) => {}
        }
    }
    out.trim().to_owned()
}

pub(super) fn runs(pieces: &[Piece]) -> Option<Vec<Vec<Run>>> {
    if !pieces.iter().any(|piece| matches!(piece, Piece::Stack(..))) {
        return None;
    }
    let mut lines: Vec<Vec<Run>> = vec![Vec::new()];
    for piece in pieces {
        if matches!(piece, Piece::Break) {
            lines.push(Vec::new());
            continue;
        }
        let Some(line) = lines.last_mut() else {
            continue;
        };
        match piece {
            Piece::Stack(upper, lower, kind, style) => line.push(Run::Stack {
                upper: upper.clone(),
                lower: lower.clone(),
                kind: *kind,
                height: style.height,
            }),
            Piece::Run(text, style) => match line.last_mut() {
                Some(Run::Text { text: last, height })
                    if height.to_bits() == style.height.to_bits() =>
                {
                    last.push_str(text);
                }
                _ => line.push(Run::Text {
                    text: text.clone(),
                    height: style.height,
                }),
            },
            Piece::Break | Piece::Side(_) => {}
        }
    }
    Some(lines)
}

pub(super) fn all_finite(values: &[f64]) -> bool {
    values.iter().all(|value| value.is_finite())
}

pub(super) fn finite(mark: &Mark) -> bool {
    let all = all_finite;
    match mark {
        Mark::Line(ends) => all(ends),
        Mark::Poly { points, bulges, .. } => all(points) && all(bulges),
        Mark::Circle { centre, radius } => all(centre) && radius.is_finite(),
        Mark::Arc {
            centre,
            radius,
            angles,
        } => all(centre) && radius.is_finite() && all(angles),
        Mark::Ellipse {
            centre,
            major,
            ratio,
            params,
        } => all(centre) && all(major) && ratio.is_finite() && params.is_none_or(|p| all(&p)),
        Mark::Spline(curve) => {
            all(&curve.control) && all(&curve.fit) && all(&curve.knots) && all(&curve.weights)
        }
        Mark::Text(lettering) => {
            all(&lettering.at)
                && all(&[
                    lettering.height,
                    lettering.rotation,
                    lettering.factor,
                    lettering.oblique,
                ])
                && lettering.width.is_none_or(f64::is_finite)
                && lettering
                    .runs
                    .iter()
                    .flatten()
                    .flatten()
                    .all(|run| match run {
                        Run::Text { height, .. } | Run::Stack { height, .. } => height.is_finite(),
                    })
        }
        Mark::Dimension { measurement, .. } => measurement.is_none_or(f64::is_finite),
        Mark::Hatch(fill) => {
            fill.loops.iter().all(|ring| all(ring))
                && fill.lines.iter().all(|row| all(row))
                && fill.angle.is_finite()
                && fill.scale.is_finite()
        }
        Mark::Insert(placed) => {
            all(&placed.at)
                && all(&placed.scale)
                && placed.rotation.is_finite()
                && placed.array.is_none_or(|array| all(&array))
                && placed.attribs.iter().all(|attrib| {
                    all(&attrib.at) && attrib.height.is_finite() && attrib.rotation.is_finite()
                })
        }
        Mark::Point(at) => all(at),
        Mark::Solid(points) => all(points),
    }
}

pub(super) const fn dimension_kind(kind: DimensionType) -> u8 {
    match kind {
        DimensionType::Linear => 0,
        DimensionType::Aligned => 1,
        DimensionType::Angular => 2,
        DimensionType::Diameter => 3,
        DimensionType::Radius => 4,
        DimensionType::Angular3Point => 5,
        DimensionType::Ordinate => 6,
        DimensionType::ArcLength => 8,
        DimensionType::LargeRadial => 9,
    }
}

pub(super) fn fill(hatch: &Hatch) -> Fill {
    let mirror = if flipped(&hatch.normal) { -1.0 } else { 1.0 };
    let loops = rings(hatch, HATCH_FINE)
        .into_iter()
        .map(|mut ring| {
            ring.dedup_by(|a, b| a.x.to_bits() == b.x.to_bits() && a.y.to_bits() == b.y.to_bits());
            let closed = ring.len() > 2
                && ring
                    .first()
                    .zip(ring.last())
                    .is_some_and(|(a, b)| (a.x - b.x).abs() <= 1e-9 && (a.y - b.y).abs() <= 1e-9);
            if closed {
                ring.pop();
            }
            ring
        })
        .filter(|ring| ring.len() >= 2)
        .map(|ring| ring.iter().flat_map(|p| [mirror * p.x, p.y]).collect())
        .collect();
    let solid = hatch.is_solid;
    let name = hatch.pattern.name.trim();
    Fill {
        loops,
        solid,
        pattern: (!name.is_empty()).then(|| name.to_owned()),
        angle: upright(mirror, hatch.pattern_angle.to_degrees()),
        scale: hatch.pattern_scale,
        lines: if solid {
            Vec::new()
        } else {
            hatch
                .pattern
                .lines
                .iter()
                .map(|line| {
                    let mut row = vec![
                        upright(mirror, line.angle.to_degrees()),
                        mirror * line.base_point.x,
                        line.base_point.y,
                        mirror * line.offset.x,
                        line.offset.y,
                    ];
                    row.extend(&line.dash_lengths);
                    row
                })
                .collect()
        },
    }
}

fn upright(mirror: f64, degrees: f64) -> f64 {
    if mirror < 0.0 {
        180.0 - degrees
    } else {
        degrees
    }
}

pub(super) fn layers(doc: &CadDocument) -> Vec<Layer> {
    doc.layers
        .iter()
        .map(|layer| Layer {
            name: layer.name.clone(),
            color: match &layer.color {
                Ink::Rgb { r, g, b } => Color::Rgb([*r, *g, *b]),
                Ink::Index(index) => Color::Index(i16::from(*index)),
                _ => Color::Index(7),
            },
            linetype: layer.line_type.clone(),
            lineweight: match layer.line_weight {
                LineWeight::Value(value) => Some(value),
                _ => None,
            },
            off: layer.flags.off || layer.flags.frozen,
            locked: layer.flags.locked,
        })
        .collect()
}
