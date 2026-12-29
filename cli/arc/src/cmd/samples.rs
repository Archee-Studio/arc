use arc_cad::cam::{
    Allowance, FaceMillSpec, MaterialCuttingSpec, StockBox, Tool, ToolKind, Toolpath, emit_gcode,
    plan_face_milling, solve_cutting_params,
};
use arc_cad::ecad::pcb::{
    Board, BoardOutline, CopperLayer, DrcRules, LayerClass, Net, Stackup,
};
use arc_cad::robotics::{
    GeomPlacement, Inertial, Joint, JointKind, JointLimits, Link, RobotModel, VisualGeom,
};
use arc_kernel::geom::{Aabb3, Transform3, Vec3};

use crate::error::DriveError;

pub(super) fn emit_default_gcode(pkg: &str, scale_m: f64) -> Result<String, DriveError> {
    let span_mm = (scale_m * 1000.0).max(10.0);
    let bounds = Aabb3::try_new(Vec3::new(0.0, 0.0, -5.0), Vec3::new(span_mm, span_mm, 0.0))?;
    let stock = StockBox::from_part_aabb(bounds, Allowance::new(2.0, 2.0, 0.0)?)?;
    let tool = Tool::new(Tool {
        number: 1,
        kind: ToolKind::Endmill,
        diameter_mm: 6.0,
        flutes: 4,
        flute_length_mm: 18.0,
        max_rpm: 12_000.0,
        surface_speed_m_min: 180.0,
        chip_load_mm: 0.05,
    })?;
    let op = plan_face_milling(
        "face",
        FaceMillSpec {
            stock,
            stepover_mm: 4.0,
            stepdown_mm: 1.0,
            safe_z: 10.0,
            lead_in_mm: 2.0,
            tool,
            params: solve_cutting_params(
                &tool,
                1.0,
                4.0,
                &MaterialCuttingSpec::new("Al6061-T6", 700.0, 15.0, 0.85)?,
            )?,
        },
    )?;
    let toolpath = Toolpath::new(pkg, 10.0, vec![op])?;
    let prog = emit_gcode(&toolpath, 3_000.0)?;
    Ok(prog.gcode)
}

pub(super) fn sample_board(pkg: &str) -> Result<Board, DriveError> {
    Ok(Board {
        name: pkg.to_owned(),
        version: "0.1.0".to_owned(),
        outline: BoardOutline::rect(0.0, 0.0, 40.0, 30.0)?,
        stackup: Stackup {
            copper_layers: vec![CopperLayer {
                name: "F.Cu".to_owned(),
                index: 0,
                is_internal: false,
                copper_oz: 1.0,
                layer_class: LayerClass::ExternalUncoated,
            }],
            dielectrics: Vec::new(),
        },
        nets: vec![Net {
            name: "GND".to_owned(),
            peak_voltage_v: 5.0,
            max_current_a: 1.0,
            temp_rise_c: 10.0,
            min_width_override_mm: None,
        }],
        components: Vec::new(),
        vias: Vec::new(),
        traces: Vec::new(),
        diff_pairs: Vec::new(),
        rules: DrcRules::ipc_class3(),
    })
}

pub(super) fn sample_robot(pkg: &str, scale_m: f64) -> Result<RobotModel, DriveError> {
    let len = scale_m.max(0.1);
    let links = vec![
        Link {
            name: "base".to_owned(),
            inertial: Some(Inertial::solid_box(1.0, Vec3::new(len, len, len), Vec3::ZERO)?),
            visual: Some(GeomPlacement {
                origin: Transform3::IDENTITY,
                geom: VisualGeom::Box {
                    size: Vec3::new(len, len, len),
                },
            }),
            collision: None,
        },
        Link {
            name: "arm".to_owned(),
            inertial: Some(Inertial::cylinder(0.5, len * 0.2, len, Vec3::ZERO)?),
            visual: Some(GeomPlacement {
                origin: Transform3::IDENTITY,
                geom: VisualGeom::Cylinder {
                    radius: len * 0.2,
                    length: len,
                },
            }),
            collision: None,
        },
    ];
    let joints = vec![Joint {
        name: "j1".to_owned(),
        kind: JointKind::Revolute,
        parent: "base".to_owned(),
        child: "arm".to_owned(),
        origin: Transform3::IDENTITY,
        axis: Vec3::UNIT_Z,
        secondary_axis: None,
        limits: Some(JointLimits {
            lower: -1.5,
            upper: 1.5,
            effort_nm: 10.0,
            velocity_rad_s: 2.0,
        }),
        actuator: None,
    }];
    Ok(RobotModel::serial(pkg, links, joints))
}
