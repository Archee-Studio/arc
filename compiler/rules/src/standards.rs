use core::f64::consts::{FRAC_PI_2, PI};
use core::fmt;
use serde::Serialize;

const RAD_TO_AM: f64 = 10_800.0 / PI;
const AM_TO_RAD: f64 = PI / 10_800.0;
const REV_M_HR: f64 = 1_000_000.0 / 60.0;
const INV_SQRT_3: f64 = 0.577_350_269_189_625_8;
const INV_TWO_PI: f64 = 0.5 / PI;
const A_ISO_MIN: f64 = 0.1;
const A_ISO_CAP: f64 = 50.0;
const A_ISO_FLOOR: f64 = 0.508_340_368_504_988_5;
const A_ISO_EXP: f64 = -9.185;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum CheckStatus {
    Pass,
    Fail,
}

impl CheckStatus {
    #[must_use]
    pub const fn is_pass(self) -> bool {
        matches!(self, Self::Pass)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ContactRegime {
    FullWidth,
    PartialWidth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ContributorKind {
    LinkBending,
    JointTorsion,
    ActuatorBacklash,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum StandardsError {
    NonFinite(&'static str),
    MustBePositive(&'static str),
    MustBeNonNegative(&'static str),
    EmptyInput(&'static str),
    InvalidRange(&'static str),
}

impl fmt::Display for StandardsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite(k) => write!(f, "{k}: non-finite"),
            Self::MustBePositive(k) => write!(f, "{k}: must be > 0"),
            Self::MustBeNonNegative(k) => write!(f, "{k}: must be >= 0"),
            Self::EmptyInput(k) => write!(f, "{k}: empty"),
            Self::InvalidRange(k) => write!(f, "{k}: out of range"),
        }
    }
}

impl std::error::Error for StandardsError {}

#[inline]
fn req_fin(v: f64, k: &'static str) -> Result<(), StandardsError> {
    if v.is_finite() {
        Ok(())
    } else {
        Err(StandardsError::NonFinite(k))
    }
}
#[inline]
fn req_pos(v: f64, k: &'static str) -> Result<(), StandardsError> {
    req_fin(v, k)?;
    if v > 0.0 {
        Ok(())
    } else {
        Err(StandardsError::MustBePositive(k))
    }
}
#[inline]
fn req_nn(v: f64, k: &'static str) -> Result<(), StandardsError> {
    req_fin(v, k)?;
    if v >= 0.0 {
        Ok(())
    } else {
        Err(StandardsError::MustBeNonNegative(k))
    }
}
#[inline]
fn all_pos(xs: &[(f64, &'static str)]) -> Result<(), StandardsError> {
    for &(v, k) in xs {
        req_pos(v, k)?;
    }
    Ok(())
}
#[inline]
fn all_nn(xs: &[(f64, &'static str)]) -> Result<(), StandardsError> {
    for &(v, k) in xs {
        req_nn(v, k)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct KhBetaInput {
    pub face_width_mm: f64,
    pub tangential_load_n: f64,
    pub mesh_stiffness_n_per_mm_um: f64,
    pub elastic_misalign_um: f64,
    pub manufacturing_misalign_um: f64,
    pub lead_crowning_um: f64,
    pub running_in_um: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct KhBetaResult {
    pub f_beta_x_um: f64,
    pub f_beta_y_um: f64,
    pub specific_load_n_per_mm: f64,
    pub kh_beta: f64,
    pub regime: ContactRegime,
}

#[inline]
fn kh_core(i: &KhBetaInput, inv_fm: f64) -> KhBetaResult {
    let f_beta_x_um =
        (i.elastic_misalign_um + i.manufacturing_misalign_um - i.lead_crowning_um).max(0.0);
    let f_beta_y_um = (f_beta_x_um - i.running_in_um).max(0.0);
    let ratio = (i.face_width_mm * f_beta_y_um * i.mesh_stiffness_n_per_mm_um) * inv_fm;
    let (kh_beta, regime) = if ratio <= 2.0 {
        (0.5_f64.mul_add(ratio, 1.0), ContactRegime::FullWidth)
    } else {
        ((2.0 * ratio).sqrt(), ContactRegime::PartialWidth)
    };
    KhBetaResult {
        f_beta_x_um,
        f_beta_y_um,
        specific_load_n_per_mm: i.tangential_load_n / i.face_width_mm,
        kh_beta,
        regime,
    }
}

pub fn iso6336_kh_beta(i: &KhBetaInput) -> Result<KhBetaResult, StandardsError> {
    all_pos(&[
        (i.face_width_mm, "b"),
        (i.tangential_load_n, "fm"),
        (i.mesh_stiffness_n_per_mm_um, "cg"),
    ])?;
    all_nn(&[
        (i.elastic_misalign_um, "fsh"),
        (i.manufacturing_misalign_um, "fma"),
        (i.lead_crowning_um, "cb"),
        (i.running_in_um, "yb"),
    ])?;
    Ok(kh_core(i, 1.0 / i.tangential_load_n))
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct MeshStageInput {
    pub pitch_radius_mm: f64,
    pub center_distance_mm: f64,
    pub pressure_angle_rad: f64,
    pub downstream_ratio: f64,
    pub delta_a_min_mm: f64,
    pub delta_a_max_mm: f64,
    pub e_sn_upper_mm: f64,
    pub e_si_lower_mm: f64,
    pub radial_runout_mm: f64,
    pub delta_temp_c: f64,
    pub alpha_casing_per_c: f64,
    pub alpha_wheel_per_c: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct BacklashStageResult {
    pub j_t_min_mm: f64,
    pub j_t_max_mm: f64,
    pub j_t_rss_mm: f64,
    pub j_t_thermal_mm: f64,
    pub output_arcmin_min: f64,
    pub output_arcmin_max: f64,
    pub output_arcmin_rss: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct BacklashStackResult {
    pub output_arcmin_min: f64,
    pub output_arcmin_max: f64,
    pub output_arcmin_rss: f64,
    pub stage_count: usize,
    pub status: CheckStatus,
}

#[inline]
fn check_stage(s: &MeshStageInput) -> Result<(), StandardsError> {
    all_pos(&[
        (s.pitch_radius_mm, "r_p"),
        (s.center_distance_mm, "a"),
        (s.pressure_angle_rad, "alpha"),
        (s.downstream_ratio, "ratio"),
    ])?;
    if s.pressure_angle_rad >= FRAC_PI_2 {
        return Err(StandardsError::InvalidRange("alpha"));
    }
    if s.downstream_ratio < 1.0 {
        return Err(StandardsError::InvalidRange("ratio"));
    }
    for &(v, k) in &[
        (s.delta_a_min_mm, "da_min"),
        (s.delta_a_max_mm, "da_max"),
        (s.e_sn_upper_mm, "e_sn"),
        (s.e_si_lower_mm, "e_si"),
        (s.delta_temp_c, "dt"),
        (s.alpha_casing_per_c, "a_c"),
        (s.alpha_wheel_per_c, "a_w"),
    ] {
        req_fin(v, k)?;
    }
    if s.delta_a_max_mm < s.delta_a_min_mm {
        return Err(StandardsError::InvalidRange("da_max"));
    }
    if s.e_sn_upper_mm < s.e_si_lower_mm {
        return Err(StandardsError::InvalidRange("e_sn"));
    }
    req_nn(s.radial_runout_mm, "f_r")
}

#[inline]
fn bl_parts(s: &MeshStageInput, tan_a: f64) -> (f64, f64, f64, f64, f64) {
    let (ja0, ja1) = (
        2.0 * s.delta_a_min_mm * tan_a,
        2.0 * s.delta_a_max_mm * tan_a,
    );
    let (je0, je1) = (-s.e_sn_upper_mm, -s.e_si_lower_mm);
    let j_th = 2.0
        * s.center_distance_mm
        * s.delta_temp_c
        * (s.alpha_casing_per_c - s.alpha_wheel_per_c)
        * tan_a;
    let mean = 0.5_f64.mul_add(ja0 + ja1 + je0 + je1, j_th);
    let (ha, he, hr) = (
        0.5 * (ja1 - ja0),
        0.5 * (je1 - je0),
        0.5 * s.radial_runout_mm * tan_a,
    );
    (
        mean,
        ha + he + hr,
        (ha * ha + he * he + hr * hr).sqrt(),
        j_th,
        RAD_TO_AM / (s.pitch_radius_mm * s.downstream_ratio),
    )
}

pub fn iso1328_stage_backlash(s: &MeshStageInput) -> Result<BacklashStageResult, StandardsError> {
    check_stage(s)?;
    let (mean, h_wc, h_rss, j_t_thermal_mm, sc) = bl_parts(s, s.pressure_angle_rad.tan());
    let (j_t_min_mm, j_t_max_mm, j_t_rss_mm) = (
        (mean - h_wc).max(0.0),
        (mean + h_wc).max(0.0),
        (mean + h_rss).max(0.0),
    );
    Ok(BacklashStageResult {
        j_t_min_mm,
        j_t_max_mm,
        j_t_rss_mm,
        j_t_thermal_mm,
        output_arcmin_min: j_t_min_mm * sc,
        output_arcmin_max: j_t_max_mm * sc,
        output_arcmin_rss: j_t_rss_mm * sc,
    })
}

pub fn iso1328_backlash_stack(
    stages: &[MeshStageInput],
    max_allowed_arcmin: Option<f64>,
) -> Result<BacklashStackResult, StandardsError> {
    if stages.is_empty() {
        return Err(StandardsError::EmptyInput("stages"));
    }
    if let Some(v) = max_allowed_arcmin {
        req_nn(v, "max_arcmin")?;
    }
    let (mut mean_a, mut wc_h, mut rss_v) = (0.0, 0.0, 0.0);
    for s in stages {
        check_stage(s)?;
        let (mean, h_wc, h_rss, _jt, sc) = bl_parts(s, s.pressure_angle_rad.tan());
        mean_a += mean * sc;
        wc_h += h_wc * sc;
        let rs = h_rss * sc;
        rss_v = rs.mul_add(rs, rss_v);
    }
    let (output_arcmin_min, output_arcmin_max, output_arcmin_rss) = (
        (mean_a - wc_h).max(0.0),
        (mean_a + wc_h).max(0.0),
        (mean_a + rss_v.sqrt()).max(0.0),
    );
    let status = match max_allowed_arcmin {
        Some(lim) if output_arcmin_max > lim => CheckStatus::Fail,
        _ => CheckStatus::Pass,
    };
    Ok(BacklashStackResult {
        output_arcmin_min,
        output_arcmin_max,
        output_arcmin_rss,
        stage_count: stages.len(),
        status,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct FastenerJointInput {
    pub min_preload_n: f64,
    pub tightening_factor: f64,
    pub embedding_loss_n: f64,
    pub axial_load_n: f64,
    pub shear_load_n: f64,
    pub friction_interface: f64,
    pub friction_thread: f64,
    pub fastener_compliance_mm_per_n: f64,
    pub plate_compliance_mm_per_n: f64,
    pub stress_area_mm2: f64,
    pub pitch_diameter_mm: f64,
    pub thread_pitch_mm: f64,
    pub head_contact_area_mm2: f64,
    pub yield_strength_mpa: f64,
    pub limit_pressure_mpa: f64,
    pub interface_count: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct FastenerJointResult {
    pub phi_k: f64,
    pub f_m_max_n: f64,
    pub f_k_req_n: f64,
    pub f_k_res_n: f64,
    pub sigma_red_mpa: f64,
    pub surface_pressure_mpa: f64,
    pub sf_slip: f64,
    pub sf_separation: f64,
    pub sf_yield: f64,
    pub sf_surface_pressure: f64,
    pub status: CheckStatus,
}

#[inline]
fn sf(cap: f64, dem: f64) -> f64 {
    if dem > 0.0 {
        cap / dem
    } else if cap >= 0.0 {
        f64::INFINITY
    } else {
        0.0
    }
}

#[inline]
fn vdi_core(i: &FastenerJointInput, inv_as: f64, inv_wp: f64, tq_c: f64) -> FastenerJointResult {
    let phi_k = i.plate_compliance_mm_per_n
        / (i.fastener_compliance_mm_per_n + i.plate_compliance_mm_per_n);
    let f_m_max_n = i.tightening_factor * i.min_preload_n;
    let avail = i.min_preload_n - i.embedding_loss_n;
    let fa_p = (1.0 - phi_k) * i.axial_load_n;
    let f_k_res_n = avail - fa_p;
    let slip_req = i.shear_load_n / (i.interface_count * i.friction_interface);
    let fs_max = phi_k.mul_add(i.axial_load_n, f_m_max_n);
    let sz = fs_max * inv_as;
    let tau = (f_m_max_n * tq_c) * inv_wp;
    let sigma_red_mpa = (sz * sz + 3.0 * tau * tau).sqrt();
    let surface_pressure_mpa = fs_max / i.head_contact_area_mm2;
    let (sf_slip, sf_separation) = (sf(f_k_res_n, slip_req), sf(avail, fa_p));
    let (sf_yield, sf_surface_pressure) = (
        sf(i.yield_strength_mpa, sigma_red_mpa),
        sf(i.limit_pressure_mpa, surface_pressure_mpa),
    );
    let ok = sf_slip >= 1.0
        && sf_separation >= 1.0
        && sf_yield >= 1.0
        && sf_surface_pressure >= 1.0
        && f_k_res_n >= slip_req;
    FastenerJointResult {
        phi_k,
        f_m_max_n,
        f_k_req_n: slip_req + fa_p,
        f_k_res_n,
        sigma_red_mpa,
        surface_pressure_mpa,
        sf_slip,
        sf_separation,
        sf_yield,
        sf_surface_pressure,
        status: if ok {
            CheckStatus::Pass
        } else {
            CheckStatus::Fail
        },
    }
}

pub fn vdi2230_joint_check(i: &FastenerJointInput) -> Result<FastenerJointResult, StandardsError> {
    all_pos(&[
        (i.min_preload_n, "f_m_min"),
        (i.tightening_factor, "alpha_a"),
        (i.friction_interface, "mu_t"),
        (i.fastener_compliance_mm_per_n, "d_s"),
        (i.plate_compliance_mm_per_n, "d_p"),
        (i.stress_area_mm2, "a_s"),
        (i.pitch_diameter_mm, "d_2"),
        (i.thread_pitch_mm, "p"),
        (i.head_contact_area_mm2, "a_p"),
        (i.yield_strength_mpa, "r_p"),
        (i.limit_pressure_mpa, "p_g"),
        (i.interface_count, "q_f"),
    ])?;
    all_nn(&[
        (i.embedding_loss_n, "f_z"),
        (i.axial_load_n, "f_a"),
        (i.shear_load_n, "f_q"),
        (i.friction_thread, "mu_g"),
    ])?;
    if i.tightening_factor < 1.0 {
        return Err(StandardsError::InvalidRange("alpha_a"));
    }
    if i.interface_count < 1.0 {
        return Err(StandardsError::InvalidRange("q_f"));
    }
    let ds = (4.0 * i.stress_area_mm2 / PI).sqrt();
    let inv_wp = 16.0 / (PI * ds * ds * ds);
    let tq_c = i.thread_pitch_mm.mul_add(
        INV_TWO_PI,
        i.pitch_diameter_mm * i.friction_thread * INV_SQRT_3,
    );
    Ok(vdi_core(i, 1.0 / i.stress_area_mm2, inv_wp, tq_c))
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct NeedleLifeInput {
    pub dynamic_rating_c_n: f64,
    pub radial_load_n: f64,
    pub axial_load_n: f64,
    pub x_factor: f64,
    pub y_factor: f64,
    pub inner_rpm: f64,
    pub carrier_rpm: f64,
    pub operating_viscosity_cst: f64,
    pub reference_viscosity_cst: f64,
    pub contamination_ec: f64,
    pub fatigue_limit_cu_n: f64,
    pub reliability_a1: f64,
    pub target_life_hours: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct NeedleLifeResult {
    pub equivalent_load_n: f64,
    pub relative_rpm: f64,
    pub kappa: f64,
    pub a_iso: f64,
    pub l10_rev_millions: f64,
    pub l10h_hours: f64,
    pub l_nmh_hours: f64,
    pub status: CheckStatus,
}

#[inline]
fn a_iso_ck(k_raw: f64) -> f64 {
    let k = k_raw.clamp(0.1, 4.0);
    if k < 0.4 {
        1.5859 - 1.3993 / k.powf(0.054_381)
    } else if k < 1.0 {
        1.5859 - 1.2348 / k.powf(0.190_87)
    } else {
        1.5859 - 1.2348 / k.powf(0.071_739)
    }
    .max(0.0)
}

#[inline]
fn a_iso_fast(ck: f64, s_pow04: f64) -> f64 {
    let inner = 1.0 - ck * s_pow04;
    if inner <= A_ISO_FLOOR {
        return A_ISO_CAP;
    }
    (A_ISO_MIN * inner.powf(A_ISO_EXP)).clamp(A_ISO_MIN, A_ISO_CAP)
}

#[inline]
fn iso281_core(i: &NeedleLifeInput, ck: f64) -> Result<NeedleLifeResult, StandardsError> {
    let equivalent_load_n = i
        .x_factor
        .mul_add(i.radial_load_n, i.y_factor * i.axial_load_n);
    req_pos(equivalent_load_n, "p_eq")?;
    let relative_rpm = (i.inner_rpm - i.carrier_rpm).abs();
    req_pos(relative_rpm, "n_rel")?;
    let inv_p = 1.0 / equivalent_load_n;
    let r = i.dynamic_rating_c_n * inv_p;
    let l10_rev_millions = (r * r * r) * r.cbrt();
    let l10h_hours = l10_rev_millions * REV_M_HR / relative_rpm;
    let kappa = i.operating_viscosity_cst / i.reference_viscosity_cst;
    let s = (i.contamination_ec * i.fatigue_limit_cu_n * inv_p).max(0.0);
    let a_iso = a_iso_fast(ck, s.powf(0.4));
    let l_nmh_hours = i.reliability_a1 * a_iso * l10h_hours;
    let status = if l_nmh_hours >= i.target_life_hours {
        CheckStatus::Pass
    } else {
        CheckStatus::Fail
    };
    Ok(NeedleLifeResult {
        equivalent_load_n,
        relative_rpm,
        kappa,
        a_iso,
        l10_rev_millions,
        l10h_hours,
        l_nmh_hours,
        status,
    })
}

pub fn iso281_needle_life(i: &NeedleLifeInput) -> Result<NeedleLifeResult, StandardsError> {
    all_pos(&[
        (i.dynamic_rating_c_n, "c"),
        (i.operating_viscosity_cst, "nu"),
        (i.reference_viscosity_cst, "nu1"),
        (i.fatigue_limit_cu_n, "cu"),
        (i.reliability_a1, "a1"),
        (i.target_life_hours, "tgt"),
    ])?;
    all_nn(&[
        (i.radial_load_n, "fr"),
        (i.axial_load_n, "fa"),
        (i.x_factor, "x"),
        (i.y_factor, "y"),
        (i.contamination_ec, "ec"),
    ])?;
    req_fin(i.inner_rpm, "ni")?;
    req_fin(i.carrier_rpm, "nc")?;
    if i.contamination_ec > 1.0 {
        return Err(StandardsError::InvalidRange("ec"));
    }
    iso281_core(
        i,
        a_iso_ck(i.operating_viscosity_cst / i.reference_viscosity_cst),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ArmStage {
    pub stage_id: u32,
    pub link_length_mm: f64,
    pub modulus_mpa: f64,
    pub inertia_mm4: f64,
    pub torsional_stiffness_nm_per_rad: f64,
    pub backlash_arcmin: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArmPose<'a> {
    pub tip_load_n: f64,
    pub moment_arms_mm: &'a [f64],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ArmComplianceResult {
    pub worst_pose_index: usize,
    pub worst_tip_sag_mm: f64,
    pub bending_sag_mm: f64,
    pub torsion_sag_mm: f64,
    pub backlash_sag_mm: f64,
    pub governing_stage_id: u32,
    pub governing_kind: ContributorKind,
    pub governing_sag_mm: f64,
    pub budget_mm: f64,
    pub status: CheckStatus,
}

#[inline]
fn stage_coeffs(s: &ArmStage) -> Result<(f64, f64, f64), StandardsError> {
    req_nn(s.link_length_mm, "length")?;
    let bend_c = if s.link_length_mm > 0.0 {
        all_pos(&[(s.modulus_mpa, "e"), (s.inertia_mm4, "i")])?;
        let l = s.link_length_mm;
        (l * l * l) / (3.0 * s.modulus_mpa * s.inertia_mm4)
    } else {
        all_nn(&[(s.modulus_mpa, "e"), (s.inertia_mm4, "i")])?;
        0.0
    };
    req_pos(s.torsional_stiffness_nm_per_rad, "k_theta")?;
    req_nn(s.backlash_arcmin, "backlash")?;
    Ok((
        bend_c,
        1.0e-3 / s.torsional_stiffness_nm_per_rad,
        s.backlash_arcmin * AM_TO_RAD,
    ))
}

#[inline]
fn pick_gov(best: &mut (f64, u32, ContributorKind), id: u32, kind: ContributorKind, sag: f64) {
    if sag > best.0 {
        *best = (sag, id, kind);
    }
}

pub fn arm_compliance_rollup(
    stages: &[ArmStage],
    poses: &[ArmPose<'_>],
    budget_mm: f64,
) -> Result<ArmComplianceResult, StandardsError> {
    if stages.is_empty() {
        return Err(StandardsError::EmptyInput("stages"));
    }
    if poses.is_empty() {
        return Err(StandardsError::EmptyInput("poses"));
    }
    req_pos(budget_mm, "budget")?;
    let mut cache = [(0.0_f64, 0.0_f64, 0.0_f64); 16];
    let use_cache = stages.len() <= cache.len();
    for (idx, s) in stages.iter().enumerate() {
        let c = stage_coeffs(s)?;
        if let (true, Some(slot)) = (use_cache, cache.get_mut(idx)) {
            *slot = c;
        }
    }
    let (mut w_idx, mut w_sag, mut bb, mut bt, mut bbl) = (0_usize, -1.0_f64, 0.0, 0.0, 0.0);
    let mut b_gov = (-1.0_f64, 0_u32, ContributorKind::LinkBending);
    for (p_idx, pose) in poses.iter().enumerate() {
        req_nn(pose.tip_load_n, "f_tip")?;
        if pose.moment_arms_mm.len() != stages.len() {
            return Err(StandardsError::InvalidRange("arms"));
        }
        let (mut pb, mut pt, mut pbl) = (0.0, 0.0, 0.0);
        let mut p_gov = (-1.0_f64, 0_u32, ContributorKind::LinkBending);
        for ((si, st), &arm) in stages.iter().enumerate().zip(pose.moment_arms_mm) {
            req_nn(arm, "arm")?;
            let (bc, ik, blr) = match (use_cache, cache.get(si)) {
                (true, Some(&c)) => c,
                _ => stage_coeffs(st)?,
            };
            let (sb, st_s, sbl) = (
                pose.tip_load_n * bc,
                pose.tip_load_n * arm * arm * ik,
                arm * blr,
            );
            pb += sb;
            pt += st_s;
            pbl += sbl;
            pick_gov(&mut p_gov, st.stage_id, ContributorKind::LinkBending, sb);
            pick_gov(&mut p_gov, st.stage_id, ContributorKind::JointTorsion, st_s);
            pick_gov(
                &mut p_gov,
                st.stage_id,
                ContributorKind::ActuatorBacklash,
                sbl,
            );
        }
        let tot = pb + pt + pbl;
        if tot > w_sag {
            w_sag = tot;
            w_idx = p_idx;
            bb = pb;
            bt = pt;
            bbl = pbl;
            b_gov = p_gov;
        }
    }
    Ok(ArmComplianceResult {
        worst_pose_index: w_idx,
        worst_tip_sag_mm: w_sag,
        bending_sag_mm: bb,
        torsion_sag_mm: bt,
        backlash_sag_mm: bbl,
        governing_stage_id: b_gov.1,
        governing_kind: b_gov.2,
        governing_sag_mm: b_gov.0,
        budget_mm,
        status: if w_sag <= budget_mm {
            CheckStatus::Pass
        } else {
            CheckStatus::Fail
        },
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct StandardsSweepSummary {
    pub evaluated: usize,
    pub fail_count: usize,
    pub max_kh_beta: f64,
    pub max_backlash_arcmin: f64,
    pub min_sf_slip: f64,
    pub min_l_nmh_hours: f64,
    pub max_tip_sag_mm: f64,
}

pub fn sweep_standards_corners(
    corners: usize,
    kh_b: &KhBetaInput,
    ms_b: &MeshStageInput,
    jt_b: &FastenerJointInput,
    nd_b: &NeedleLifeInput,
    arm_budget_mm: f64,
) -> Result<StandardsSweepSummary, StandardsError> {
    let (mut max_kh, mut max_bl, mut max_sag) = (0.0_f64, 0.0_f64, 0.0_f64);
    let (mut min_slip, mut min_life, mut fail_count) = (f64::INFINITY, f64::INFINITY, 0_usize);
    let tan_a = ms_b.pressure_angle_rad.tan();
    let lin_am = RAD_TO_AM / (ms_b.pitch_radius_mm * ms_b.downstream_ratio);
    let ds = (4.0 * jt_b.stress_area_mm2 / PI).sqrt();
    let (inv_wp, inv_as) = (16.0 / (PI * ds * ds * ds), 1.0 / jt_b.stress_area_mm2);
    let tq_c = jt_b.thread_pitch_mm.mul_add(
        INV_TWO_PI,
        jt_b.pitch_diameter_mm * jt_b.friction_thread * INV_SQRT_3,
    );
    let ck = a_iso_ck(nd_b.operating_viscosity_cst / nd_b.reference_viscosity_cst);
    let mut rng = 0x9E37_79B9_7F4A_7C15_u64;
    for _ in 0..corners {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        let sp = (f64::from(u32::try_from(rng >> 40).unwrap_or(0)) * (1.0 / 16_777_216.0))
            .mul_add(0.20, 0.90);
        let mut ki = *kh_b;
        ki.tangential_load_n *= sp;
        ki.elastic_misalign_um *= sp;
        let kh = kh_core(&ki, 1.0 / ki.tangential_load_n);
        let mut ms = *ms_b;
        ms.delta_temp_c *= sp;
        let (mean, h_wc, _hr, _jt, _sc) = bl_parts(&ms, tan_a);
        let bl = (mean + h_wc).max(0.0) * lin_am;
        let mut jt = *jt_b;
        jt.shear_load_n *= sp;
        jt.axial_load_n *= sp;
        let jr = vdi_core(&jt, inv_as, inv_wp, tq_c);
        let mut nd = *nd_b;
        nd.radial_load_n *= sp;
        let nr = iso281_core(&nd, ck)?;
        let sag = 0.04_f64.mul_add(bl, 2.10) * sp;
        max_kh = max_kh.max(kh.kh_beta);
        max_bl = max_bl.max(bl);
        min_slip = min_slip.min(jr.sf_slip);
        min_life = min_life.min(nr.l_nmh_hours);
        max_sag = max_sag.max(sag);
        if !jr.status.is_pass() || !nr.status.is_pass() || sag > arm_budget_mm {
            fail_count += 1;
        }
    }
    Ok(StandardsSweepSummary {
        evaluated: corners,
        fail_count,
        max_kh_beta: max_kh,
        max_backlash_arcmin: max_bl,
        min_sf_slip: min_slip,
        min_l_nmh_hours: min_life,
        max_tip_sag_mm: max_sag,
    })
}

#[cfg(test)]
#[path = "standards.test.rs"]
mod tests;
