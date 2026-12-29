use std::collections::BTreeSet;

use acadrust::{CadDocument, EntityType, types::{Vector2, Vector3}};

fn qf(v: f64) -> String {
    if !v.is_finite() {
        return "nf".into();
    }
    format!("{:.4}", if v.abs() < 5e-5 { 0.0 } else { v })
}

fn q2(v: Vector2) -> String {
    format!("{},{}", qf(v.x), qf(v.y))
}

fn qv(v: Vector3) -> String {
    format!("{},{},{}", qf(v.x), qf(v.y), qf(v.z))
}

fn qvs(vs: &[Vector3]) -> String {
    vs.iter().copied().map(qv).collect::<Vec<_>>().join(";")
}

pub(super) fn entity_sig(e: &EntityType) -> String {
    let l = &e.common().layer;
    match e {
        EntityType::Line(e) => format!("{l}|L|{}->{}", qv(e.start), qv(e.end)),
        EntityType::Circle(e) => format!("{l}|C|{}|{}", qv(e.center), qf(e.radius)),
        EntityType::Arc(e) => format!(
            "{l}|A|{}|{}|{},{}",
            qv(e.center),
            qf(e.radius),
            qf(e.start_angle),
            qf(e.end_angle)
        ),
        EntityType::Ellipse(e) => format!(
            "{l}|E|{}|{}|{}|{},{}",
            qv(e.center),
            qv(e.major_axis),
            qf(e.minor_axis_ratio),
            qf(e.start_parameter),
            qf(e.end_parameter)
        ),
        EntityType::LwPolyline(e) => format!(
            "{l}|LW|{}|{}",
            e.is_closed,
            e.vertices
                .iter()
                .map(|v| format!("{}@{}", q2(v.location), qf(v.bulge)))
                .collect::<Vec<_>>()
                .join(";")
        ),
        EntityType::Polyline2D(e) => format!(
            "{l}|P2|{}|{}",
            e.is_closed(),
            e.vertices
                .iter()
                .map(|v| format!("{}@{}", qv(v.location), qf(v.bulge)))
                .collect::<Vec<_>>()
                .join(";")
        ),
        EntityType::Polyline3D(e) => format!(
            "{l}|P3|{}|{}",
            e.is_closed(),
            e.vertices
                .iter()
                .map(|v| qv(v.position))
                .collect::<Vec<_>>()
                .join(";")
        ),
        EntityType::Text(e) => format!(
            "{l}|T|{}|{}|{}|{:?}",
            qv(e.insertion_point),
            qf(e.height),
            qf(e.rotation),
            e.value
        ),
        EntityType::MText(e) => format!(
            "{l}|MT|{}|{}|{}|{:?}",
            qv(e.insertion_point),
            qf(e.height),
            qf(e.rotation),
            e.value
        ),
        EntityType::Dimension(e) => {
            let b = e.base();
            format!(
                "{l}|D|{}|{}|{:?}",
                qv(b.definition_point),
                qv(b.text_middle_point),
                b.text
            )
        }
        EntityType::Leader(e) => format!("{l}|LD|{}", qvs(&e.vertices)),
        EntityType::Hatch(e) => format!(
            "{l}|H|{:?}|{}|{}|{}",
            e.pattern.name,
            qf(e.pattern_scale),
            qf(e.pattern_angle),
            e.paths.len()
        ),
        EntityType::Solid(e) => format!(
            "{l}|S|{}",
            qvs(&[
                e.first_corner,
                e.second_corner,
                e.third_corner,
                e.fourth_corner
            ])
        ),
        EntityType::Insert(e) => format!(
            "{l}|I|{:?}|{}|{},{},{}|{}",
            e.block_name,
            qv(e.insert_point),
            qf(e.x_scale()),
            qf(e.y_scale()),
            qf(e.z_scale()),
            qf(e.rotation)
        ),
        EntityType::Spline(e) => format!("{l}|SP|{}|{}", e.degree, qvs(&e.control_points)),
        EntityType::Point(e) => format!("{l}|PT|{}", qv(e.location)),
        _ => format!("{l}|O"),
    }
}

pub(super) fn entity_signatures(doc: &CadDocument) -> Vec<String> {
    let mut s: Vec<String> = doc.entities().map(entity_sig).collect();
    s.sort();
    s
}

pub(super) fn layer_names(doc: &CadDocument) -> BTreeSet<String> {
    doc.layers.iter().map(|l| l.name.clone()).collect()
}
