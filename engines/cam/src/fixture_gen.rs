use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::error::CamError;

const KURT_6IN_WIDTH_MM: f64 = 152.4;
const KURT_6IN_MOUNT_SPACING_MM: f64 = 98.4;
const KURT_6IN_MOUNT_HOLE_D_MM: f64 = 13.5;
const KURT_MIN_JAW_THICKNESS_MM: f64 = 25.4;
const KURT_MIN_JAW_HEIGHT_MM: f64 = 44.45;
const MIN_REAR_WALL_MM: f64 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FixtureStyle {
    SoftJawPair,
    ViseStop,
    DrillJig,
}

impl FixtureStyle {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SoftJawPair => "soft-jaw-pair",
            Self::ViseStop => "vise-stop",
            Self::DrillJig => "drill-jig",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FixtureRequest {
    pub part_name: String,
    pub part_bbox_mm: [f64; 3],
    pub cylindrical_od_mm: Option<f64>,
    pub drill_holes_xy_d: Vec<[f64; 3]>,
    pub style: FixtureStyle,
    pub vise_width_mm: f64,
    pub clearance_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeneratedFixture {
    pub style: FixtureStyle,
    pub name: String,
    pub jaw_size_mm: [f64; 3],
    pub clamping_force_note: String,
    pub arcl: String,
}

fn require_finite(what: &'static str, value: f64) -> Result<f64, CamError> {
    if !value.is_finite() {
        return Err(CamError::NotFinite { what, value });
    }
    Ok(value)
}

fn require_positive_finite(what: &'static str, value: f64) -> Result<f64, CamError> {
    let v = require_finite(what, value)?;
    if v <= 0.0 {
        return Err(CamError::NotPositive { what, value: v });
    }
    Ok(v)
}

fn require_non_negative_finite(what: &'static str, value: f64) -> Result<f64, CamError> {
    let v = require_finite(what, value)?;
    if v < 0.0 {
        return Err(CamError::Negative { what, value: v });
    }
    Ok(v)
}

fn validate_request(req: &FixtureRequest) -> Result<(), CamError> {
    let [bx, by, bz] = req.part_bbox_mm;
    require_positive_finite("part_bbox_mm.x", bx)?;
    require_positive_finite("part_bbox_mm.y", by)?;
    require_positive_finite("part_bbox_mm.z", bz)?;
    require_positive_finite("vise_width_mm", req.vise_width_mm)?;
    require_non_negative_finite("clearance_mm", req.clearance_mm)?;
    if let Some(od) = req.cylindrical_od_mm {
        require_positive_finite("cylindrical_od_mm", od)?;
    }
    for &[hx, hy, hd] in &req.drill_holes_xy_d {
        require_finite("drill_hole.x", hx)?;
        require_finite("drill_hole.y", hy)?;
        require_positive_finite("drill_hole.d", hd)?;
    }
    Ok(())
}

fn sanitize_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_us = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_us = false;
        } else if !last_us {
            out.push('_');
            last_us = true;
        }
    }
    let trimmed = out.trim_end_matches('_');
    if trimmed.is_empty() {
        "workpiece".to_owned()
    } else if trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("p_{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

fn mount_spacing_for_vise(vise_width_mm: f64) -> f64 {
    if (vise_width_mm - KURT_6IN_WIDTH_MM).abs() <= 20.0 || vise_width_mm >= 130.0 {
        KURT_6IN_MOUNT_SPACING_MM.min((vise_width_mm - 28.0).max(20.0))
    } else {
        (vise_width_mm * 0.64).max(20.0)
    }
}

fn build_soft_jaw_pair(
    req: &FixtureRequest,
    base: &str,
) -> Result<GeneratedFixture, std::fmt::Error> {
    let [px, py, pz] = req.part_bbox_mm;
    let c = req.clearance_mm;
    let mount_pitch = mount_spacing_for_vise(req.vise_width_mm);
    let side_margin = 16.0;
    let name = format!("{base}_soft_jaw_pair");

    let (jaw_w, jaw_t, jaw_h, mount_y, pocket_d, form, params, feature, pocket_at, note) =
        if let Some(od) = req.cylindrical_od_mm {
            let cradle_d = od + c;
            let grip_d = (cradle_d * 0.35).max(4.0);
            let jw = req
                .vise_width_mm
                .max(cradle_d + 2.0 * side_margin)
                .max(mount_pitch + 32.0);
            let jt = (grip_d + MIN_REAR_WALL_MM).max(KURT_MIN_JAW_THICKNESS_MM);
            let jh = (pz * 0.65 + 18.0).max(KURT_MIN_JAW_HEIGHT_MM);
            let params =
                format!("  in cradle_d = {cradle_d:.2} mm\n  in grip_depth = {grip_d:.2} mm\n");
            let feat = "  v_cradle = cylinder { d = cradle_d, length = grip_depth, cut = true }";
            let at = ("v_cradle", jw * 0.5, jh - grip_d * 0.5);
            let note = format!(
                "6061-T6 twin soft jaws with V-cradle for OD {od:.2} mm (+{c:.2} mm clearance); Kurt mount pitch {mount_pitch:.1} mm. Tighten vise evenly for 4-point line contact; clamp torque 40-60 Nm max to prevent wall deflection; skim jaw datum before first cut."
            );
            (
                jw,
                jt,
                jh,
                jh * 0.5,
                "grip_depth",
                "v-cradle",
                params,
                feat,
                at,
                note,
            )
        } else {
            let pocket_w = px + 2.0 * c;
            let pocket_dp = (py * 0.35 + c).max(4.0);
            let step_h = (pz * 0.5).clamp(3.0, 22.0);
            let jw = req
                .vise_width_mm
                .max(pocket_w + 2.0 * side_margin)
                .max(mount_pitch + 32.0);
            let jt = (pocket_dp + MIN_REAR_WALL_MM).max(KURT_MIN_JAW_THICKNESS_MM);
            let jh = (step_h + 26.0).max(KURT_MIN_JAW_HEIGHT_MM);
            let params = format!(
                "  in pocket_w = {pocket_w:.2} mm\n  in pocket_d = {pocket_dp:.2} mm\n  in step_h = {step_h:.2} mm\n"
            );
            let feat = "  step_pocket = block { length = pocket_w, width = step_h, height = pocket_d, cut = true }";
            let at = ("step_pocket", jw * 0.5, jh - step_h * 0.5);
            let note = format!(
                "6061-T6 twin soft jaws with stepped pocket {pocket_w:.2} x {pocket_dp:.2} x {step_h:.2} mm (clearance {c:.2} mm); Kurt mount pitch {mount_pitch:.1} mm. Seat workpiece dead-flat on step floor; apply 45-70 Nm vise torque and verify >= 3 mm engagement depth."
            );
            (
                jw,
                jt,
                jh,
                jh * 0.38,
                "pocket_d",
                "stepped-pocket",
                params,
                feat,
                at,
                note,
            )
        };

    let (feat_name, p_cx, p_cy) = pocket_at;
    let mx_l = (jaw_w - mount_pitch) * 0.5;
    let mx_r = (jaw_w + mount_pitch) * 0.5;
    let mut arcl = String::new();
    write!(
        arcl,
        "arc 0.1.0\n\n\
part {name} {{\n\
  in jaw_w = {jaw_w:.2} mm\n\
  in jaw_h = {jaw_h:.2} mm\n\
  in jaw_t = {jaw_t:.2} mm\n\
  in mount_pitch = {mount_pitch:.2} mm\n\
{params}\
  in clearance = {c:.2} mm\n\n\
  material = \"6061-T6\"\n\
  fixture_style = \"soft-jaw-pair\"\n\
  jaw_qty = 2\n\
  cradle_form = \"{form}\"\n\n\
  jaw_body = block {{ length = jaw_w, width = jaw_h, height = jaw_t }}\n\
  mount_left = cylinder {{ d = {KURT_6IN_MOUNT_HOLE_D_MM:.2} mm, length = jaw_t, cut = true }}\n\
  mount_right = cylinder {{ d = {KURT_6IN_MOUNT_HOLE_D_MM:.2} mm, length = jaw_t, cut = true }}\n\
{feature}\n\
  join mount_left in jaw_body.top {{ at = [{mx_l:.2} mm, {mount_y:.2} mm] }}\n\
  join mount_right in jaw_body.top {{ at = [{mx_r:.2} mm, {mount_y:.2} mm] }}\n\
  join {feat_name} in jaw_body.top {{ at = [{p_cx:.2} mm, {p_cy:.2} mm] }}\n\n\
  check jaw_t - {pocket_d} >= {MIN_REAR_WALL_MM:.2} mm, \"keep rear wall rigid\"\n\
  check mount_pitch < jaw_w - 16 mm, \"mount holes need edge land\"\n\
}}\n"
    )?;

    Ok(GeneratedFixture {
        style: FixtureStyle::SoftJawPair,
        name,
        jaw_size_mm: [jaw_w, jaw_t, jaw_h],
        clamping_force_note: note,
        arcl,
    })
}

fn build_vise_stop(req: &FixtureRequest, base: &str) -> Result<GeneratedFixture, std::fmt::Error> {
    let [px, py, pz] = req.part_bbox_mm;
    let c = req.clearance_mm;
    let name = format!("{base}_vise_stop");
    let slot_travel = (px * 0.5).clamp(25.0, 80.0);
    let arm_len = slot_travel + 42.0;
    let bracket_w = (py * 0.4).clamp(25.0, 48.0);
    let bracket_h = (pz * 0.6 + 22.0).clamp(32.0, 90.0);
    let slot_w = 9.0;
    let base_t = 12.0;
    let mid_y = bracket_w * 0.5;
    let slot_x = arm_len * 0.6;
    let bore_x = arm_len - 12.0;

    let mut arcl = String::new();
    write!(
        arcl,
        "arc 0.1.0\n\n\
part {name} {{\n\
  in arm_len = {arm_len:.2} mm\n\
  in bracket_w = {bracket_w:.2} mm\n\
  in bracket_h = {bracket_h:.2} mm\n\
  in slot_travel = {slot_travel:.2} mm\n\
  in slot_w = {slot_w:.2} mm\n\
  in base_t = {base_t:.2} mm\n\
  in stop_offset = {c:.2} mm\n\n\
  material = \"6061-T6\"\n\
  fixture_style = \"vise-stop\"\n\n\
  base_block = block {{ length = arm_len, width = bracket_w, height = base_t }}\n\
  datum_arm = block {{ length = 14 mm, width = bracket_w, height = bracket_h }}\n\
  adjust_slot = block {{ length = slot_travel, width = slot_w, height = base_t, cut = true }}\n\
  contact_pin = cylinder {{ d = 10.00 mm, length = 10 mm }}\n\
  mount_bore = cylinder {{ d = {slot_w:.2} mm, length = base_t, cut = true }}\n\
  join datum_arm on base_block.top {{ at = [7 mm, {mid_y:.2} mm] }}\n\
  join adjust_slot in base_block.top {{ at = [{slot_x:.2} mm, {mid_y:.2} mm] }}\n\
  join mount_bore in base_block.top {{ at = [{bore_x:.2} mm, {mid_y:.2} mm] }}\n\
  join contact_pin on datum_arm.top {{ at = [7 mm, {mid_y:.2} mm] }}\n\n\
  check base_t >= 10 mm, \"stop base must resist clamp chatter\"\n\
  check slot_travel >= 20 mm, \"slot needs usable adjustment range\"\n\
}}\n"
    )?;

    let note = format!(
        "Repeatable datum end-stop bracket with {slot_travel:.1} mm slotted travel ({slot_w:.1} mm M8 screw slot). Seat workpiece lightly against contact pin before locking vise; torque lock screw to 24.6 Nm (ISO 898-1 8.8) to prevent datum creep."
    );
    Ok(GeneratedFixture {
        style: FixtureStyle::ViseStop,
        name,
        jaw_size_mm: [arm_len, bracket_w, base_t + bracket_h],
        clamping_force_note: note,
        arcl,
    })
}

fn build_drill_jig(req: &FixtureRequest, base: &str) -> Result<GeneratedFixture, std::fmt::Error> {
    let [px, py, pz] = req.part_bbox_mm;
    let c = req.clearance_mm;
    let (wall, base_t, top_t, sleeve_h) = (8.0, 6.0, 10.0, 8.0);
    let outer_x = px + 2.0 * (wall + c);
    let outer_y = py + 2.0 * (wall + c);
    let cradle_h = base_t + pz + c;
    let outer_z = cradle_h + top_t + sleeve_h;
    let (nest_x, nest_y, nest_z) = (px + 2.0 * c, py + 2.0 * c, pz + c);
    let (cx, cy) = (outer_x * 0.5, outer_y * 0.5);
    let hole_count = req.drill_holes_xy_d.len();
    let name = format!("{base}_drill_jig");

    let mut arcl = String::new();
    write!(
        arcl,
        "arc 0.1.0\n\n\
part {name} {{\n\
  in outer_x = {outer_x:.2} mm\n\
  in outer_y = {outer_y:.2} mm\n\
  in outer_z = {outer_z:.2} mm\n\
  in part_x = {px:.2} mm\n\
  in part_y = {py:.2} mm\n\
  in part_z = {pz:.2} mm\n\
  in wall = {wall:.2} mm\n\
  in clearance = {c:.2} mm\n\
  in top_t = {top_t:.2} mm\n\
  in sleeve_h = {sleeve_h:.2} mm\n\n\
  material = \"PETG-CF\"\n\
  fixture_style = \"drill-jig\"\n\
  hole_count = {hole_count}\n\n\
  cradle_base = block {{ length = outer_x, width = outer_y, height = {cradle_h:.2} mm }}\n\
  nest_cut = block {{ length = {nest_x:.2} mm, width = {nest_y:.2} mm, height = {nest_z:.2} mm, cut = true }}\n\
  join nest_cut in cradle_base.top {{ at = [{cx:.2} mm, {cy:.2} mm] }}\n\
  guide_plate = block {{ length = outer_x, width = outer_y, height = top_t }}\n\
  join guide_plate on cradle_base.top {{ at = [{cx:.2} mm, {cy:.2} mm] }}\n"
    )?;

    for (idx, &[hx, hy, hd]) in req.drill_holes_xy_d.iter().enumerate() {
        let n = idx + 1;
        let (od, gd, len) = (hd + 6.0, hd + 0.1, top_t + sleeve_h);
        let (px_h, py_h) = (wall + c + hx, wall + c + hy);
        write!(
            arcl,
            "  sleeve_{n} = cylinder {{ d = {od:.2} mm, length = sleeve_h }}\n\
  guide_bore_{n} = cylinder {{ d = {gd:.2} mm, length = {len:.2} mm, cut = true }}\n\
  join sleeve_{n} on guide_plate.top {{ at = [{px_h:.2} mm, {py_h:.2} mm] }}\n\
  join guide_bore_{n} in guide_plate.top {{ at = [{px_h:.2} mm, {py_h:.2} mm] }}\n"
        )?;
    }

    arcl.push_str(
        "\n  check wall >= 6 mm, \"3D-printed cradle wall needs stiffness\"\n\
  check top_t >= 8 mm, \"guide plate must keep drill axis true\"\n\
}\n",
    );

    let note = format!(
        "3D-printable PETG-CF slip-fit cradle (+{c:.2} mm per side) with {hole_count} drill-bushing guide sleeve(s). Print >= 5 perimeters and 40% gyroid infill; hold with hand toggle clamp (avoid high vise crush load); press steel slip-fit bushings for runs over 10 parts."
    );
    Ok(GeneratedFixture {
        style: FixtureStyle::DrillJig,
        name,
        jaw_size_mm: [outer_x, outer_y, outer_z],
        clamping_force_note: note,
        arcl,
    })
}

#[expect(
    clippy::missing_errors_doc,
    reason = "CamError names the invalid field"
)]
pub fn generate_fixture(request: &FixtureRequest) -> Result<GeneratedFixture, CamError> {
    validate_request(request)?;
    let base = sanitize_ident(&request.part_name);
    let built = match request.style {
        FixtureStyle::SoftJawPair => build_soft_jaw_pair(request, &base),
        FixtureStyle::ViseStop => build_vise_stop(request, &base),
        FixtureStyle::DrillJig => build_drill_jig(request, &base),
    };
    built.map_err(|_err| CamError::NonFiniteMove)
}

#[cfg(test)]
#[path = "fixture_gen.test.rs"]
mod tests;
