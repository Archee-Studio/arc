use std::f64::consts::FRAC_PI_2;

use crate::lower::{Node, Value};
use arc_kernel::solid::Body;

use super::{
    EPS, MIN_TEETH, angle_fact, angle_rad, f64_to_teeth, find_bore_d_mm, find_crown_span,
    length_fact, node_for_path, plain_fact, plain_number, positive_length_mm,
};

#[derive(Debug, Clone, PartialEq)]
pub struct BevelToothHint {
    pub module_mm: f64,
    pub teeth: u32,
    pub cone_deg: f64,
    pub tip_cone_deg: Option<f64>,
    pub root_cone_deg: Option<f64>,
    pub cone_distance_mm: Option<f64>,
    pub pitch_d_mm: Option<f64>,
    pub tip_d_mm: Option<f64>,
    pub root_d_mm: Option<f64>,
    pub bore_d_mm: f64,
    pub face_width_mm: f64,
    pub axis_origin: [f64; 3],
    pub axis_dir: [f64; 3],
    pub axis_x: [f64; 3],
}

fn valid_cone_rad(rad: f64) -> Option<f64> {
    (rad.is_finite() && rad > EPS && rad < FRAC_PI_2 - EPS).then_some(rad)
}

pub(in crate::project::parts) fn extract_bevel_teeth(
    root: &Node,
    body: &Body,
) -> Option<BevelToothHint> {
    let node = node_for_path(root, &body.path)?;
    let record = node.hint("cad", "teeth");
    let kind_text = record
        .and_then(|rec| rec.field("kind").and_then(Value::text))
        .or_else(|| node.hint("cad", "kind").and_then(Value::text))
        .unwrap_or("")
        .to_ascii_lowercase();
    if kind_text != "bevel" {
        return None;
    }
    let module_mm = record
        .and_then(|rec| rec.field("module").and_then(positive_length_mm))
        .or_else(|| length_fact(node, &["module", "m"]))?;
    let raw_teeth = record
        .and_then(|rec| rec.field("teeth").and_then(plain_number))
        .or_else(|| plain_fact(node, &["teeth", "z"]))?;
    let teeth = f64_to_teeth(raw_teeth, MIN_TEETH)?;
    let cone_rad = record
        .and_then(|rec| {
            rec.field("cone")
                .or_else(|| rec.field("pitch_cone"))
                .and_then(angle_rad)
        })
        .or_else(|| angle_fact(node, &["cone", "pitch_cone"]))
        .or_else(|| {
            let mate = plain_fact(node, &["mate", "mate_teeth", "z2"])?;
            Some((raw_teeth / mate).atan())
        })
        .and_then(valid_cone_rad)?;
    let tip_cone_deg = record
        .and_then(|rec| rec.field("tip_cone").and_then(angle_rad))
        .or_else(|| angle_fact(node, &["tip_cone"]))
        .and_then(valid_cone_rad)
        .map(f64::to_degrees);
    let root_cone_deg = record
        .and_then(|rec| rec.field("root_cone").and_then(angle_rad))
        .or_else(|| angle_fact(node, &["root_cone"]))
        .and_then(valid_cone_rad)
        .map(f64::to_degrees);
    let pitch_d_mm = record
        .and_then(|rec| rec.field("pitch").and_then(positive_length_mm))
        .or_else(|| length_fact(node, &["pitch_d", "d"]))
        .or(Some(module_mm * raw_teeth));
    let tip_d_mm = record
        .and_then(|rec| rec.field("tip").and_then(positive_length_mm))
        .or_else(|| length_fact(node, &["tip_d"]));
    let root_d_mm = record
        .and_then(|rec| rec.field("root").and_then(positive_length_mm))
        .or_else(|| length_fact(node, &["root_d"]));
    let cone_distance_mm = record
        .and_then(|rec| {
            rec.field("cone_distance")
                .or_else(|| rec.field("re"))
                .and_then(positive_length_mm)
        })
        .or_else(|| length_fact(node, &["cone_distance", "re"]))
        .or_else(|| pitch_d_mm.map(|d| 0.5 * d / cone_rad.sin()));
    let span = find_crown_span(body, node, tip_d_mm)?;
    let resolved_root = root_d_mm.unwrap_or_else(|| {
        pitch_d_mm.map_or(2.0 * span.outer_r - 2.4 * module_mm, |p| {
            (p - 2.4 * module_mm * cone_rad.cos()).max(1.0)
        })
    });
    let bore_d_mm = find_bore_d_mm(body, node, span.dir, resolved_root);
    let face_width_mm = length_fact(node, &["face", "width", "face_width"])
        .unwrap_or_else(|| span.width() / cone_rad.cos());
    Some(BevelToothHint {
        module_mm,
        teeth,
        cone_deg: cone_rad.to_degrees(),
        tip_cone_deg,
        root_cone_deg,
        cone_distance_mm,
        pitch_d_mm,
        tip_d_mm: tip_d_mm.or(Some(2.0 * span.outer_r)),
        root_d_mm,
        bore_d_mm,
        face_width_mm,
        axis_origin: [span.origin.x, span.origin.y, span.origin.z],
        axis_dir: [span.dir.x, span.dir.y, span.dir.z],
        axis_x: [span.x.x, span.x.y, span.x.z],
    })
}

#[cfg(test)]
mod tests {
    use crate::lower::{Node, Quantity, Value};
    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3, Vertex};

    use super::extract_bevel_teeth;
    use crate::project::parts::teeth::extract_gear_teeth;

    #[test]
    fn extracts_bevel_hint_without_spur_fallback() -> Result<(), String> {
        let mut root = Node::told("Gearbox", "gb".to_owned(), Vec::new());
        let cone = (18.0_f64 / 36.0_f64).atan();
        let mut bevel = Node::told(
            "BevelPinion",
            "gb.pinion".to_owned(),
            vec![
                ("module", Value::Number(Quantity::length(4.0))),
                ("teeth", Value::Number(Quantity::plain(18.0))),
                ("cone", Value::Number(Quantity::turn(cone))),
                ("pitch_d", Value::Number(Quantity::length(72.0))),
                ("tip_d", Value::Number(Quantity::length(79.155))),
                ("root_d", Value::Number(Quantity::length(63.413))),
                ("bore", Value::Number(Quantity::length(24.0))),
                (
                    "cad",
                    Value::Record(vec![("kind".to_owned(), Value::Text("bevel".to_owned()))]),
                ),
            ],
        );
        bevel.name = "pinion".to_owned();
        root.nodes.push(bevel);

        let body = Body {
            path: "gb.pinion".to_owned(),
            leaves: vec![Leaf::new(
                "gb.pinion",
                Shape::Turn {
                    outline: Outline {
                        vertices: vec![
                            Vertex { x: 0.0, y: 12.0, bulge: 0.0 },
                            Vertex { x: 20.0, y: 12.0, bulge: 0.0 },
                            Vertex { x: 20.0, y: 30.0, bulge: 0.0 },
                            Vertex { x: 0.0, y: 39.5, bulge: 0.0 },
                        ],
                    },
                    sweep: std::f64::consts::TAU,
                },
                Pose::new(V3::default(), V3::X, V3::Z),
            )],
        };

        if extract_gear_teeth(&root, &body).is_some() {
            return Err("bevel gear must not produce cylindrical GearToothHint".to_owned());
        }
        let hint = extract_bevel_teeth(&root, &body)
            .ok_or_else(|| "missing bevel tooth hint".to_owned())?;
        if (hint.module_mm - 4.0).abs() > 1e-6 || hint.teeth != 18 {
            return Err(format!("unexpected bevel spec: {hint:?}"));
        }
        if (hint.cone_deg - cone.to_degrees()).abs() > 1e-4 {
            return Err(format!("unexpected cone angle: {}", hint.cone_deg));
        }
        if hint.pitch_d_mm != Some(72.0)
            || hint.tip_d_mm != Some(79.155)
            || hint.root_d_mm != Some(63.413)
        {
            return Err(format!("unexpected diameters: {hint:?}"));
        }
        if (hint.bore_d_mm - 24.0).abs() > 1e-6 {
            return Err(format!("unexpected bore: {}", hint.bore_d_mm));
        }
        Ok(())
    }
}
