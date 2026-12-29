mod delta;
mod dof;
mod emit_mjcf;
mod emit_sdf;
mod emit_urdf;
mod emit_xml;
mod error;
mod inertia;
mod jacobian;
mod kinematics;
mod model;
mod validate;
mod validate_extras;

pub const PACKAGE_VERSION: &str = "0.1.0";

pub use delta::{
    DeltaParams, DeltaWorkspaceReport, delta_condition_number, delta_fk, delta_ik,
    delta_ik_branch, delta_jacobian, delta_manipulability, delta_min_singular_value,
    verify_delta_workspace,
};
pub use dof::{
    JointDofEntry, MechanismClass, MobilityReport, MobilityWarning, analyze_mobility,
};
pub use emit_mjcf::emit_mjcf;
pub use emit_sdf::emit_sdf;
pub use emit_urdf::emit_urdf;
pub use emit_xml::{
    BUNDLE_DIGEST_DOMAIN, MJCF_DIGEST_DOMAIN, RobotBundle, SDF_DIGEST_DOMAIN,
    URDF_DIGEST_DOMAIN, digest_robot_bundle, escape_xml, rotation_to_quat, rotation_to_rpy,
    write_robot_bundle,
};
pub use error::RoboticsError;
pub use inertia::{principal_moments, validate_inertia};
pub use jacobian::{
    Jacobian, SingularityReport, analyze_singularity, geometric_jacobian, linear_manipulability,
    numerical_jacobian, yoshikawa_manipulability,
};
pub use kinematics::{
    GravityReport, TorqueMargin, check_gravity_torque_margins, forward_kinematics, gravity_torques,
};
pub use model::{
    ActuatorKind, ActuatorSpec, GeomPlacement, InertiaTensor, Inertial, Joint, JointKind,
    JointLimits, Link, LoopConstraint, Payload, RobotModel, Site, TendonSpec, TouchSensor,
    VisualGeom, parse_robot_quantity,
};
pub use validate::{ValidatedRobot, validate_robot};
