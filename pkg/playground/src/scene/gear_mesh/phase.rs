use std::collections::VecDeque;
use std::f64::consts::PI;

use arc_kernel::geom::Vec3;
use arc_paper::SolidPart;

use super::{EPS, LocalFrame};

struct GearMeshEntry {
    part_idx: usize,
    frame: LocalFrame,
    module_mm: f64,
    teeth: u32,
    r_pitch_mm: f64,
    signed_helix_rad: f64,
    face_width_mm: f64,
}

impl GearMeshEntry {
    fn from_part(part_idx: usize, part: &SolidPart) -> Option<Self> {
        let hint = part.gear_teeth.as_ref()?;
        if hint.is_worm
            || hint.is_worm_wheel
            || !hint.module_mm.is_finite()
            || hint.module_mm <= EPS
            || !hint.face_width_mm.is_finite()
            || hint.face_width_mm <= EPS
            || hint.teeth < 4
        {
            return None;
        }
        let abs_helix_deg = hint.helix_deg.abs();
        if !abs_helix_deg.is_finite() || abs_helix_deg >= 59.0 {
            return None;
        }
        let frame = LocalFrame::from_hint(hint)?;
        let cos_beta = abs_helix_deg.to_radians().cos();
        let r_pitch_mm = 0.5 * (hint.module_mm / cos_beta) * f64::from(hint.teeth);
        let signed_helix_rad = if hint.left_hand {
            -abs_helix_deg.to_radians()
        } else {
            abs_helix_deg.to_radians()
        };
        Some(Self {
            part_idx,
            frame,
            module_mm: hint.module_mm,
            teeth: hint.teeth,
            r_pitch_mm,
            signed_helix_rad,
            face_width_mm: hint.face_width_mm,
        })
    }
}

fn mate_phase_rad(a: &GearMeshEntry, phase_a: f64, b: &GearMeshEntry) -> Option<f64> {
    let s = a.frame.z.dot(b.frame.z);
    if s.abs() < 0.99 {
        return None;
    }
    let m_tol = 0.05 * a.module_mm.max(1.0);
    if (a.module_mm - b.module_mm).abs() > m_tol {
        return None;
    }
    let d = Vec3::new(
        b.frame.origin.x - a.frame.origin.x,
        b.frame.origin.y - a.frame.origin.y,
        b.frame.origin.z - a.frame.origin.z,
    );
    let d_along = d.dot(a.frame.z);
    let d_perp = Vec3::new(
        d.x - a.frame.z.x * d_along,
        d.y - a.frame.z.y * d_along,
        d.z - a.frame.z.z * d_along,
    );
    let centre_dist = d_perp.dot(d_perp).sqrt();
    let expected_centre = a.r_pitch_mm + b.r_pitch_mm;
    if !centre_dist.is_finite()
        || centre_dist <= EPS
        || (centre_dist - expected_centre).abs() > 0.6 * a.module_mm + 1.0
    {
        return None;
    }
    let b0 = d_along;
    let b1 = d_along + s * b.face_width_mm;
    let ov_lo = 0.0_f64.max(b0.min(b1));
    let ov_hi = a.face_width_mm.min(b0.max(b1));
    if ov_hi <= ov_lo + 1.0 {
        return None;
    }
    let z_a = 0.5 * (ov_lo + ov_hi);
    let p_mid = Vec3::new(
        a.frame.origin.x + a.frame.z.x * z_a,
        a.frame.origin.y + a.frame.z.y * z_a,
        a.frame.origin.z + a.frame.z.z * z_a,
    );
    let z_b = Vec3::new(
        p_mid.x - b.frame.origin.x,
        p_mid.y - b.frame.origin.y,
        p_mid.z - b.frame.origin.z,
    )
    .dot(b.frame.z);
    let inv_c = 1.0 / centre_dist;
    let u = Vec3::new(d_perp.x * inv_c, d_perp.y * inv_c, d_perp.z * inv_c);
    let neg_u = Vec3::new(-u.x, -u.y, -u.z);
    let phi_a = u.dot(a.frame.y).atan2(u.dot(a.frame.x));
    let phi_b = neg_u.dot(b.frame.y).atan2(neg_u.dot(b.frame.x));
    let twist_a = (z_a / a.r_pitch_mm.max(EPS)) * a.signed_helix_rad.tan();
    let twist_b = (z_b / b.r_pitch_mm.max(EPS)) * b.signed_helix_rad.tan();
    let delta_a = phi_a - (phase_a + twist_a);
    let s_sign = if s >= 0.0 { 1.0 } else { -1.0 };
    let ratio = f64::from(a.teeth) / f64::from(b.teeth);
    let phase_b = phi_b - PI / f64::from(b.teeth) + s_sign * ratio * delta_a - twist_b;
    phase_b.is_finite().then_some(phase_b)
}

pub(crate) fn compute_mesh_phases(parts: &[SolidPart]) -> Vec<f64> {
    let mut phases = vec![0.0_f64; parts.len()];
    let entries: Vec<GearMeshEntry> = parts
        .iter()
        .enumerate()
        .filter_map(|(idx, part)| GearMeshEntry::from_part(idx, part))
        .collect();
    if entries.len() < 2 {
        return phases;
    }
    let mut visited = vec![false; entries.len()];
    let mut queue = VecDeque::new();
    for start in 0..entries.len() {
        if visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        if let Some(slot) = visited.get_mut(start) {
            *slot = true;
        }
        queue.push_back(start);
        while let Some(cur) = queue.pop_front() {
            let Some(gear_a) = entries.get(cur) else {
                continue;
            };
            let phase_a = phases.get(gear_a.part_idx).copied().unwrap_or(0.0);
            for next in 0..entries.len() {
                if visited.get(next).copied().unwrap_or(true) {
                    continue;
                }
                let Some(gear_b) = entries.get(next) else {
                    continue;
                };
                if let Some(phase_b) = mate_phase_rad(gear_a, phase_a, gear_b) {
                    if let Some(p_slot) = phases.get_mut(gear_b.part_idx) {
                        *p_slot = phase_b;
                    }
                    if let Some(v_slot) = visited.get_mut(next) {
                        *v_slot = true;
                    }
                    queue.push_back(next);
                }
            }
        }
    }
    phases
}

#[cfg(test)]
mod tests {
    use arc_kernel::geom::Transform3;
    use arc_kernel::mesh::{AssemblyBody, check_assembly_clashes};
    use arc_paper::GearToothHint;

    use super::{GearMeshEntry, mate_phase_rad};
    use crate::scene::gear_mesh::{LocalFrame, build_involute_gear_world};

    #[test]
    fn helical_meshing_pair_aligns_tooth_into_mate_space() -> Result<(), String> {
        let pinion_hint = GearToothHint {
            module_mm: 5.0,
            teeth: 29,
            helix_deg: 16.2,
            left_hand: false,
            is_worm: false,
            is_worm_wheel: false,
            pitch_d_mm: Some(150.999),
            tip_d_mm: Some(160.999),
            root_d_mm: Some(138.499),
            bore_d_mm: 60.0,
            face_width_mm: 104.2,
            axis_origin: [0.0, -52.1, 0.0],
            axis_dir: [0.0, 1.0, 0.0],
            axis_x: [1.0, 0.0, 0.0],
        };
        let gear_hint = GearToothHint {
            module_mm: 5.0,
            teeth: 92,
            helix_deg: 16.2,
            left_hand: true,
            is_worm: false,
            is_worm_wheel: false,
            pitch_d_mm: Some(479.031),
            tip_d_mm: Some(489.031),
            root_d_mm: Some(466.531),
            bore_d_mm: 70.0,
            face_width_mm: 99.2,
            axis_origin: [315.015, -49.6, 0.0],
            axis_dir: [0.0, 1.0, 0.0],
            axis_x: [1.0, 0.0, 0.0],
        };
        let f_pinion = LocalFrame::from_hint(&pinion_hint).ok_or("bad pinion frame")?;
        let f_gear = LocalFrame::from_hint(&gear_hint).ok_or("bad gear frame")?;
        let e_pinion = GearMeshEntry {
            part_idx: 0,
            frame: f_pinion,
            module_mm: 5.0,
            teeth: 29,
            r_pitch_mm: 0.5 * (5.0 / 16.2_f64.to_radians().cos()) * 29.0,
            signed_helix_rad: 16.2_f64.to_radians(),
            face_width_mm: 104.2,
        };
        let e_gear = GearMeshEntry {
            part_idx: 1,
            frame: f_gear,
            module_mm: 5.0,
            teeth: 92,
            r_pitch_mm: 0.5 * (5.0 / 16.2_f64.to_radians().cos()) * 92.0,
            signed_helix_rad: -16.2_f64.to_radians(),
            face_width_mm: 99.2,
        };
        let p1 = mate_phase_rad(&e_pinion, 0.0, &e_gear)
            .ok_or("expected meshing phase for 29/92 helical pair")?;
        let m_pinion = build_involute_gear_world(&pinion_hint, f_pinion, 0.0, 1e-3)
            .ok_or("failed to build pinion mesh")?;
        let m_gear = build_involute_gear_world(&gear_hint, f_gear, p1, 1e-3)
            .ok_or("failed to build gear mesh")?;
        let bodies = vec![
            AssemblyBody {
                name: "pinion".to_owned(),
                part_type: "gear".to_owned(),
                mesh: m_pinion,
                pose: Transform3::IDENTITY,
                bends: false,
            },
            AssemblyBody {
                name: "gear".to_owned(),
                part_type: "gear".to_owned(),
                mesh: m_gear,
                pose: Transform3::IDENTITY,
                bends: false,
            },
        ];
        let report = check_assembly_clashes(&bodies, 0.0).map_err(|e| e.to_string())?;
        let max_pen = report
            .clashes
            .iter()
            .map(|c| c.penetration_m)
            .fold(0.0_f64, f64::max);
        if max_pen > 0.5e-3 {
            return Err(format!(
                "aligned helical gear pair still clashes: max penetration = {:.3} mm (phase={p1:.5} rad)",
                max_pen * 1e3
            ));
        }
        Ok(())
    }
}
