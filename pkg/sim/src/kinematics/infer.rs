use arc_kernel::solid::{Body, Box3};
use arc_machine::Machine;

use crate::kinematics::MechanismSpec;

fn find_bodies<'a>(machine: &'a Machine, key: &str) -> Vec<&'a Body> {
    let k = key.to_ascii_lowercase();
    machine
        .bodies
        .iter()
        .filter(|b| b.path.to_ascii_lowercase().contains(&k))
        .collect()
}

fn body_box(body: &Body) -> Box3 {
    body.bounds().unwrap_or(Box3 {
        low: arc_kernel::solid::V3::default(),
        high: arc_kernel::solid::V3::default(),
    })
}

fn body_span_mm(body: &Body) -> f64 {
    let bb = body_box(body);
    let dx = bb.high.x - bb.low.x;
    let dy = bb.high.y - bb.low.y;
    let dz = bb.high.z - bb.low.z;
    dx.max(dy).max(dz).max(0.0)
}

fn body_center_mm(body: &Body) -> [f64; 3] {
    let bb = body_box(body);
    [
        0.5 * (bb.low.x + bb.high.x),
        0.5 * (bb.low.y + bb.high.y),
        0.5 * (bb.low.z + bb.high.z),
    ]
}

#[must_use]
pub fn infer_from_machine(machine: &Machine) -> Vec<MechanismSpec> {
    let mut specs = Vec::new();
    let cranks = find_bodies(machine, "crank");
    let rods = find_bodies(machine, "rod");
    let yokes = find_bodies(machine, "crosshead");
    let pulleys = find_bodies(machine, "pulley");

    if !yokes.is_empty() && !cranks.is_empty() {
        let crank_r = cranks.first().map(|b| (body_span_mm(b) * 0.25).max(5.0)).unwrap_or(15.0);
        let slides = find_bodies(machine, "slide");
        let slot_w = yokes
            .first()
            .map(|b| {
                let bb = body_box(b);
                (bb.high.z - bb.low.z).min(bb.high.y - bb.low.y).max(2.0)
            })
            .unwrap_or(7.0);
        let slide_t = slides
            .first()
            .map(|b| {
                let bb = body_box(b);
                (bb.high.z - bb.low.z).min(bb.high.y - bb.low.y).clamp(0.5, slot_w - 0.1)
            })
            .unwrap_or((slot_w - 0.2).max(0.5));
        specs.push(MechanismSpec::ScotchYoke {
            name: "inferred_scotch_yoke".to_owned(),
            crank_r_mm: crank_r,
            phase_offset_rad: std::f64::consts::FRAC_PI_2,
            slide_thick_mm: slide_t,
            slot_width_mm: slot_w,
        });
    } else if !cranks.is_empty() && !rods.is_empty() {
        let rod_l = rods.first().map(|b| body_span_mm(b).max(10.0)).unwrap_or(60.0);
        let crank_r = cranks
            .first()
            .map(|b| (body_span_mm(b) * 0.25).clamp(2.0, rod_l * 0.45))
            .unwrap_or(rod_l * 0.2);
        specs.push(MechanismSpec::CrankSlider {
            name: "inferred_crank_slider".to_owned(),
            crank_r_mm: crank_r,
            rod_len_mm: rod_l,
            offset_mm: 0.0,
        });
    }

    if let (Some(p0), Some(p1)) = (pulleys.first(), pulleys.get(1)) {
        let c0 = body_center_mm(p0);
        let c1 = body_center_mm(p1);
        let dx = c1[0] - c0[0];
        let dz = c1[2] - c0[2];
        let b0 = body_box(p0);
        let b1 = body_box(p1);
        let d0 = (b0.high.z - b0.low.z).max(b0.high.x - b0.low.x).max(10.0);
        let d1 = (b1.high.z - b1.low.z).max(b1.high.x - b1.low.x).max(10.0);
        if dx.hypot(dz) > 0.5 * (d0 - d1).abs() + 1.0 {
            specs.push(MechanismSpec::VBeltDrive {
                name: "inferred_v_belt".to_owned(),
                driver_d_mm: d0.min(d1),
                driven_d_mm: d0.max(d1),
                dx_mm: dx,
                dz_mm: dz,
                groove_angle_deg: 36.0,
                friction_mu: 0.35,
                slip: 0.01,
            });
        }
    }

    specs
}
