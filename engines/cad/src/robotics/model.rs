use arc_kernel::geom::{Transform3, Vec3};
use arc_kernel::units::{Dims, Quantity, parse_unit};

use crate::robotics::error::RoboticsError;

#[derive(Debug, Clone, PartialEq)]
pub struct InertiaTensor {
    pub ixx: f64,
    pub ixy: f64,
    pub ixz: f64,
    pub iyx: f64,
    pub iyy: f64,
    pub iyz: f64,
    pub izx: f64,
    pub izy: f64,
    pub izz: f64,
}

impl InertiaTensor {
    #[must_use]
    pub const fn symmetric(ixx: f64, iyy: f64, izz: f64, ixy: f64, ixz: f64, iyz: f64) -> Self {
        Self {
            ixx,
            ixy,
            ixz,
            iyx: ixy,
            iyy,
            iyz,
            izx: ixz,
            izy: iyz,
            izz,
        }
    }

    #[must_use]
    pub const fn diagonal(ixx: f64, iyy: f64, izz: f64) -> Self {
        Self::symmetric(ixx, iyy, izz, 0.0, 0.0, 0.0)
    }

    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.ixx.is_finite()
            && self.ixy.is_finite()
            && self.ixz.is_finite()
            && self.iyx.is_finite()
            && self.iyy.is_finite()
            && self.iyz.is_finite()
            && self.izx.is_finite()
            && self.izy.is_finite()
            && self.izz.is_finite()
    }

    #[must_use]
    pub fn max_asymmetry(&self) -> f64 {
        let dxy = (self.ixy - self.iyx).abs();
        let dxz = (self.ixz - self.izx).abs();
        let dyz = (self.iyz - self.izy).abs();
        dxy.max(dxz).max(dyz)
    }

    #[must_use]
    pub fn symmetrized_off_diag(&self) -> (f64, f64, f64) {
        (
            0.5 * (self.ixy + self.iyx),
            0.5 * (self.ixz + self.izx),
            0.5 * (self.iyz + self.izy),
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Inertial {
    pub mass_kg: f64,
    pub com: Vec3,
    pub inertia_tensor: InertiaTensor,
}

impl Inertial {
    pub fn cylinder(mass_kg: f64, radius_m: f64, length_m: f64, com: Vec3) -> Result<Self, RoboticsError> {
        if !mass_kg.is_finite() || mass_kg <= 0.0 {
            return Err(RoboticsError::NonPositiveMass {
                link: String::from("cylinder"),
                mass_kg,
            });
        }
        if !radius_m.is_finite() || radius_m <= 0.0 || !length_m.is_finite() || length_m <= 0.0 {
            return Err(RoboticsError::InvalidVisualGeom {
                link: String::from("cylinder"),
            });
        }
        let r2 = radius_m * radius_m;
        let ixy = mass_kg * (3.0 * r2 + length_m * length_m) / 12.0;
        let izz = 0.5 * mass_kg * r2;
        Ok(Self {
            mass_kg,
            com,
            inertia_tensor: InertiaTensor::diagonal(ixy, ixy, izz),
        })
    }

    pub fn solid_box(mass_kg: f64, size: Vec3, com: Vec3) -> Result<Self, RoboticsError> {
        if !mass_kg.is_finite() || mass_kg <= 0.0 {
            return Err(RoboticsError::NonPositiveMass {
                link: String::from("box"),
                mass_kg,
            });
        }
        if !size.is_finite() || size.x <= 0.0 || size.y <= 0.0 || size.z <= 0.0 {
            return Err(RoboticsError::InvalidVisualGeom {
                link: String::from("box"),
            });
        }
        let c = mass_kg / 12.0;
        let ixx = c * (size.y * size.y + size.z * size.z);
        let iyy = c * (size.x * size.x + size.z * size.z);
        let izz = c * (size.x * size.x + size.y * size.y);
        Ok(Self {
            mass_kg,
            com,
            inertia_tensor: InertiaTensor::diagonal(ixx, iyy, izz),
        })
    }

    pub fn sphere(mass_kg: f64, radius_m: f64, com: Vec3) -> Result<Self, RoboticsError> {
        if !mass_kg.is_finite() || mass_kg <= 0.0 {
            return Err(RoboticsError::NonPositiveMass {
                link: String::from("sphere"),
                mass_kg,
            });
        }
        if !radius_m.is_finite() || radius_m <= 0.0 {
            return Err(RoboticsError::InvalidVisualGeom {
                link: String::from("sphere"),
            });
        }
        let i = 0.4 * mass_kg * radius_m * radius_m;
        Ok(Self {
            mass_kg,
            com,
            inertia_tensor: InertiaTensor::diagonal(i, i, i),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum VisualGeom {
    Box { size: Vec3 },
    Cylinder { radius: f64, length: f64 },
    Sphere { radius: f64 },
    Mesh { uri: String, scale: Vec3 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct GeomPlacement {
    pub origin: Transform3,
    pub geom: VisualGeom,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Site {
    pub name: String,
    pub link: String,
    pub origin: Transform3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub name: String,
    pub inertial: Option<Inertial>,
    pub visual: Option<GeomPlacement>,
    pub collision: Option<GeomPlacement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointKind {
    Fixed,
    Revolute,
    Continuous,
    Prismatic,
    Universal,
    Spherical,
    Planar,
}

impl JointKind {
    #[must_use]
    pub const fn dof(self) -> usize {
        match self {
            Self::Fixed => 0,
            Self::Revolute | Self::Continuous | Self::Prismatic => 1,
            Self::Universal => 2,
            Self::Spherical | Self::Planar => 3,
        }
    }

    #[must_use]
    pub const fn as_urdf_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Revolute => "revolute",
            Self::Continuous => "continuous",
            Self::Prismatic => "prismatic",
            Self::Universal => "revolute",
            Self::Spherical => "floating",
            Self::Planar => "planar",
        }
    }

    #[must_use]
    pub const fn as_sdf_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Revolute | Self::Continuous => "revolute",
            Self::Prismatic => "prismatic",
            Self::Universal => "universal",
            Self::Spherical => "ball",
            Self::Planar => "planar",
        }
    }

    #[must_use]
    pub const fn as_mjcf_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Revolute | Self::Continuous => "hinge",
            Self::Prismatic => "slide",
            Self::Universal => "hinge",
            Self::Spherical => "ball",
            Self::Planar => "slide",
        }
    }

    #[must_use]
    pub const fn is_actuated(self) -> bool {
        !matches!(self, Self::Fixed)
    }

    #[must_use]
    pub const fn is_bounded_1dof(self) -> bool {
        matches!(self, Self::Revolute | Self::Prismatic)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JointLimits {
    pub lower: f64,
    pub upper: f64,
    pub effort_nm: f64,
    pub velocity_rad_s: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActuatorKind {
    Motor,
    Position,
    Velocity,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActuatorSpec {
    pub kind: ActuatorKind,
    pub motor_torque_nm: f64,
    pub gear_ratio: f64,
    pub max_vel: f64,
    pub ctrl_range: (f64, f64),
    pub kp: f64,
    pub kv: f64,
}

impl ActuatorSpec {
    #[must_use]
    pub const fn motor(motor_torque_nm: f64, gear_ratio: f64, max_vel: f64, ctrl_range: (f64, f64)) -> Self {
        Self {
            kind: ActuatorKind::Motor,
            motor_torque_nm,
            gear_ratio,
            max_vel,
            ctrl_range,
            kp: 0.0,
            kv: 0.0,
        }
    }

    #[must_use]
    pub const fn position(
        motor_torque_nm: f64,
        gear_ratio: f64,
        max_vel: f64,
        ctrl_range: (f64, f64),
        kp: f64,
    ) -> Self {
        Self {
            kind: ActuatorKind::Position,
            motor_torque_nm,
            gear_ratio,
            max_vel,
            ctrl_range,
            kp,
            kv: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub name: String,
    pub kind: JointKind,
    pub parent: String,
    pub child: String,
    pub origin: Transform3,
    pub axis: Vec3,
    pub secondary_axis: Option<Vec3>,
    pub limits: Option<JointLimits>,
    pub actuator: Option<ActuatorSpec>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LoopConstraint {
    SphericalConnect {
        name: String,
        site_a: String,
        site_b: String,
    },
    Weld {
        name: String,
        site_a: String,
        site_b: String,
        rel_pose: Option<Transform3>,
    },
    Distance {
        name: String,
        site_a: String,
        site_b: String,
        distance_m: f64,
    },
}

impl LoopConstraint {
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::SphericalConnect { name, .. }
            | Self::Weld { name, .. }
            | Self::Distance { name, .. } => name,
        }
    }

    #[must_use]
    pub fn sites(&self) -> (&str, &str) {
        match self {
            Self::SphericalConnect { site_a, site_b, .. }
            | Self::Weld { site_a, site_b, .. }
            | Self::Distance { site_a, site_b, .. } => (site_a, site_b),
        }
    }

    #[must_use]
    pub const fn joint_dof(&self) -> usize {
        match self {
            Self::SphericalConnect { .. } => 3,
            Self::Weld { .. } => 0,
            Self::Distance { .. } => 5,
        }
    }

    #[must_use]
    pub const fn removed_dof(&self) -> usize {
        6 - self.joint_dof()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TendonSpec {
    pub name: String,
    pub via_sites: Vec<String>,
    pub stiffness: f64,
    pub damping: f64,
    pub min_length: f64,
    pub max_length: f64,
    pub actuator_force_n: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TouchSensor {
    pub name: String,
    pub site: String,
    pub max_force_n: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RobotModel {
    pub name: String,
    pub links: Vec<Link>,
    pub joints: Vec<Joint>,
    pub sites: Vec<Site>,
    pub loop_constraints: Vec<LoopConstraint>,
    pub tendons: Vec<TendonSpec>,
    pub touch_sensors: Vec<TouchSensor>,
}

impl RobotModel {
    #[must_use]
    pub fn serial(name: impl Into<String>, links: Vec<Link>, joints: Vec<Joint>) -> Self {
        Self {
            name: name.into(),
            links,
            joints,
            sites: Vec::new(),
            loop_constraints: Vec::new(),
            tendons: Vec::new(),
            touch_sensors: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Payload {
    pub link: String,
    pub mass_kg: f64,
    pub com_offset: Vec3,
}

pub fn parse_robot_quantity(
    value: f64,
    unit_str: &str,
    expected: Dims,
) -> Result<Quantity, RoboticsError> {
    let unit = parse_unit(unit_str)?;
    let qty = Quantity::from_unit(value, &unit)?;
    if qty.dims != expected {
        return Err(RoboticsError::UnitDimensionMismatch {
            expected,
            actual: qty.dims,
        });
    }
    Ok(qty)
}
