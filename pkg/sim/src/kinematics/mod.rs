pub mod constraints;
pub mod infer;
pub mod solve;
pub mod sweep;

pub use constraints::{BeltGeometry, belt_geometry, center_distance_for_length};
pub use infer::infer_from_machine;
pub use solve::{solve_all, solve_mechanism};
pub use sweep::{analyze_machine, skin_model_margin_m, swept_clash_check};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointKind {
    Revolute,
    Prismatic,
    SlotPin,
    GearMesh,
    BeltDrive,
    ArcSlide,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MechanismSpec {
    CrankSlider {
        name: String,
        crank_r_mm: f64,
        rod_len_mm: f64,
        offset_mm: f64,
    },
    ScotchYoke {
        name: String,
        crank_r_mm: f64,
        phase_offset_rad: f64,
        slide_thick_mm: f64,
        slot_width_mm: f64,
    },
    FourBar {
        name: String,
        ground_mm: f64,
        crank_mm: f64,
        coupler_mm: f64,
        rocker_mm: f64,
        elbow_up: bool,
    },
    RadialHub {
        name: String,
        crank_throw_mm: f64,
        hub_radius_mm: f64,
        rod_len_mm: f64,
        cyl_angles_rad: Vec<f64>,
        master_keyed: bool,
    },
    VBeltDrive {
        name: String,
        driver_d_mm: f64,
        driven_d_mm: f64,
        dx_mm: f64,
        dz_mm: f64,
        groove_angle_deg: f64,
        friction_mu: f64,
        slip: f64,
    },
    StephensonLink {
        name: String,
        eccentric_r_mm: f64,
        advance_rad: f64,
        ecc_rod_mm: f64,
        link_chord_mm: f64,
        link_arc_r_mm: f64,
        notch: f64,
    },
}

impl MechanismSpec {
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::CrankSlider { name, .. }
            | Self::ScotchYoke { name, .. }
            | Self::FourBar { name, .. }
            | Self::RadialHub { name, .. }
            | Self::VBeltDrive { name, .. }
            | Self::StephensonLink { name, .. } => name.as_str(),
        }
    }

    #[must_use]
    pub fn joint_kind(&self) -> JointKind {
        match self {
            Self::CrankSlider { .. } | Self::RadialHub { .. } => JointKind::Prismatic,
            Self::ScotchYoke { .. } => JointKind::SlotPin,
            Self::FourBar { .. } => JointKind::Revolute,
            Self::VBeltDrive { .. } => JointKind::BeltDrive,
            Self::StephensonLink { .. } => JointKind::ArcSlide,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepState {
    pub theta_rad: f64,
    pub converged: bool,
    pub residual_inf: f64,
    pub displacement_mm: f64,
    pub secondary_mm: f64,
    pub obliquity_rad: f64,
    pub transmission_rad: f64,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MechanismReport {
    pub name: String,
    pub joint: JointKind,
    pub passed: bool,
    pub steps_total: usize,
    pub steps_converged: usize,
    pub mechanism_dof: usize,
    pub grashof_ok: bool,
    pub stroke_mm: f64,
    pub cylinder_strokes_mm: Vec<f64>,
    pub max_obliquity_deg: f64,
    pub min_transmission_deg: f64,
    pub max_transmission_deg: f64,
    pub max_velocity_mm_per_rad: f64,
    pub max_accel_mm_per_rad2: f64,
    pub slot_clearance_mm: Option<f64>,
    pub belt: Option<BeltGeometry>,
    pub states: Vec<StepState>,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoopReport {
    pub mechanisms: Vec<MechanismReport>,
    pub swept_steps: usize,
    pub clash_count: usize,
    pub clearance_margin_m: f64,
    pub passed: bool,
    pub issues: Vec<String>,
}
