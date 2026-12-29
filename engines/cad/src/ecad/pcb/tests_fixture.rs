use crate::ecad::pcb::{
    Board, BoardOutline, Component, CopperLayer, DielectricLayer, DiffPair, DrcRules, LayerClass,
    Net, PCB_SCHEMA_VERSION, Pad, PadShape, PcbError, Point2D, Stackup, TraceSegment, Via,
};

pub(crate) fn approx_eq(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

pub(crate) fn check(cond: bool, msg: &str) -> Result<(), Box<dyn std::error::Error>> {
    if cond { Ok(()) } else { Err(msg.into()) }
}

pub(crate) fn check_eq<T: PartialEq + core::fmt::Debug>(
    left: T,
    right: T,
    msg: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    if left == right {
        Ok(())
    } else {
        Err(format!("{msg}: left={left:?}, right={right:?}").into())
    }
}

pub(crate) fn trace(
    net: &str,
    layer: &str,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    width_mm: f64,
) -> TraceSegment {
    TraceSegment {
        net: net.to_owned(),
        layer: layer.to_owned(),
        start: Point2D::new(x0, y0),
        end: Point2D::new(x1, y1),
        width_mm,
    }
}

fn pad_smd(num: &str, net: &str, x: f64, y: f64, w: f64, h: f64, layer: &str) -> Pad {
    Pad {
        number: num.to_owned(),
        net: Some(net.to_owned()),
        position: Point2D::new(x, y),
        layers: vec![layer.to_owned()],
        shape: PadShape::Rect {
            width_mm: w,
            height_mm: h,
        },
        drill_mm: None,
    }
}

fn pad_th(num: &str, net: &str, x: f64, y: f64, dia: f64, drill: f64) -> Pad {
    Pad {
        number: num.to_owned(),
        net: Some(net.to_owned()),
        position: Point2D::new(x, y),
        layers: vec![
            "F.Cu".to_owned(),
            "In1.Cu".to_owned(),
            "In2.Cu".to_owned(),
            "B.Cu".to_owned(),
        ],
        shape: PadShape::Circle { diameter_mm: dia },
        drill_mm: Some(drill),
    }
}

fn mounting_hole(reference: &str, x: f64, y: f64) -> Component {
    Component {
        reference: reference.to_owned(),
        value: "M3".to_owned(),
        footprint: "MountingHole_3.2mm_M3".to_owned(),
        position: Point2D::new(x, y),
        rotation_deg: 0.0,
        layer: "F.Cu".to_owned(),
        pads: vec![Pad {
            number: "1".to_owned(),
            net: None,
            position: Point2D::new(x, y),
            layers: vec!["F.Cu".to_owned(), "B.Cu".to_owned()],
            shape: PadShape::Circle { diameter_mm: 6.0 },
            drill_mm: Some(3.2),
        }],
    }
}

fn net(name: &str, peak_voltage_v: f64, max_current_a: f64, temp_rise_c: f64) -> Net {
    Net {
        name: name.to_owned(),
        peak_voltage_v,
        max_current_a,
        temp_rise_c,
        min_width_override_mm: None,
    }
}

fn gnd_via(x: f64, y: f64) -> Via {
    Via {
        net: "GND".to_owned(),
        position: Point2D::new(x, y),
        pad_diameter_mm: 0.65,
        drill_mm: 0.30,
        start_layer: "F.Cu".to_owned(),
        end_layer: "B.Cu".to_owned(),
    }
}

pub(crate) fn flight_controller_board() -> Result<Board, PcbError> {
    let stackup = Stackup {
        copper_layers: vec![
            CopperLayer {
                name: "F.Cu".to_owned(),
                index: 0,
                is_internal: false,
                copper_oz: 2.0,
                layer_class: LayerClass::ExternalUncoated,
            },
            CopperLayer {
                name: "In1.Cu".to_owned(),
                index: 1,
                is_internal: true,
                copper_oz: 1.0,
                layer_class: LayerClass::Internal,
            },
            CopperLayer {
                name: "In2.Cu".to_owned(),
                index: 2,
                is_internal: true,
                copper_oz: 1.0,
                layer_class: LayerClass::Internal,
            },
            CopperLayer {
                name: "B.Cu".to_owned(),
                index: 3,
                is_internal: false,
                copper_oz: 2.0,
                layer_class: LayerClass::ExternalUncoated,
            },
        ],
        dielectrics: vec![
            DielectricLayer {
                name: "Prepreg_Top".to_owned(),
                thickness_mm: 0.18,
                er: 4.2,
                loss_tangent: 0.02,
            },
            DielectricLayer {
                name: "Core_Mid".to_owned(),
                thickness_mm: 1.06,
                er: 4.4,
                loss_tangent: 0.02,
            },
            DielectricLayer {
                name: "Prepreg_Bot".to_owned(),
                thickness_mm: 0.18,
                er: 4.2,
                loss_tangent: 0.02,
            },
        ],
    };

    let nets = vec![
        net("VIN_28V", 28.0, 6.0, 20.0),
        net("VDD_3V3", 3.3, 1.2, 15.0),
        net("CAN_P", 5.0, 0.05, 10.0),
        net("CAN_N", 5.0, 0.05, 10.0),
        net("SPI_SCK", 3.3, 0.02, 10.0),
        net("SPI_MOSI", 3.3, 0.02, 10.0),
        net("GND", 0.0, 0.0, 20.0),
    ];

    let components = vec![
        Component {
            reference: "J1".to_owned(),
            value: "XT30_28V".to_owned(),
            footprint: "Connector_2Pin_TH".to_owned(),
            position: Point2D::new(10.0, 12.0),
            rotation_deg: 0.0,
            layer: "F.Cu".to_owned(),
            pads: vec![
                pad_th("1", "VIN_28V", 10.0, 10.0, 2.2, 1.0),
                pad_th("2", "GND", 10.0, 16.0, 2.2, 1.0),
            ],
        },
        Component {
            reference: "U1".to_owned(),
            value: "TPS54302".to_owned(),
            footprint: "SOT-23-6".to_owned(),
            position: Point2D::new(26.0, 12.0),
            rotation_deg: 0.0,
            layer: "F.Cu".to_owned(),
            pads: vec![
                pad_smd("1", "VIN_28V", 24.0, 10.0, 1.2, 0.8, "F.Cu"),
                pad_smd("2", "GND", 24.0, 16.0, 1.2, 0.8, "F.Cu"),
                pad_smd("3", "VDD_3V3", 28.0, 22.0, 1.2, 0.8, "F.Cu"),
            ],
        },
        Component {
            reference: "U2".to_owned(),
            value: "STM32H743".to_owned(),
            footprint: "LQFP-100".to_owned(),
            position: Point2D::new(44.0, 30.0),
            rotation_deg: 0.0,
            layer: "F.Cu".to_owned(),
            pads: vec![
                pad_smd("1", "VDD_3V3", 40.0, 22.0, 0.8, 0.8, "F.Cu"),
                pad_smd("2", "CAN_P", 48.0, 28.0, 0.6, 0.6, "F.Cu"),
                pad_smd("3", "CAN_N", 48.0, 30.0, 0.6, 0.6, "F.Cu"),
                pad_smd("4", "SPI_SCK", 40.0, 36.0, 0.6, 0.6, "F.Cu"),
                pad_smd("5", "SPI_MOSI", 40.0, 39.0, 0.6, 0.6, "F.Cu"),
                pad_smd("6", "GND", 44.0, 44.0, 1.0, 1.0, "F.Cu"),
            ],
        },
        Component {
            reference: "J2".to_owned(),
            value: "CAN_FD".to_owned(),
            footprint: "JST_GH_3Pin".to_owned(),
            position: Point2D::new(68.0, 29.0),
            rotation_deg: 0.0,
            layer: "F.Cu".to_owned(),
            pads: vec![
                pad_smd("1", "CAN_P", 68.0, 28.0, 0.8, 0.8, "F.Cu"),
                pad_smd("2", "CAN_N", 68.0, 30.0, 0.8, 0.8, "F.Cu"),
                pad_smd("3", "GND", 68.0, 35.0, 0.8, 0.8, "F.Cu"),
            ],
        },
        Component {
            reference: "U3".to_owned(),
            value: "ICM42688P".to_owned(),
            footprint: "LGA-14".to_owned(),
            position: Point2D::new(22.0, 38.0),
            rotation_deg: 0.0,
            layer: "F.Cu".to_owned(),
            pads: vec![
                pad_smd("1", "VDD_3V3", 22.0, 32.0, 0.6, 0.6, "F.Cu"),
                pad_smd("2", "SPI_SCK", 22.0, 36.0, 0.6, 0.6, "F.Cu"),
                pad_smd("3", "SPI_MOSI", 22.0, 39.0, 0.6, 0.6, "F.Cu"),
                pad_smd("4", "GND", 22.0, 44.0, 0.8, 0.8, "F.Cu"),
            ],
        },
        mounting_hole("H1", 4.0, 4.0),
        mounting_hole("H2", 76.0, 4.0),
        mounting_hole("H3", 4.0, 56.0),
        mounting_hole("H4", 76.0, 56.0),
    ];

    let vias = vec![
        gnd_via(24.0, 16.0),
        gnd_via(44.0, 44.0),
        gnd_via(68.0, 35.0),
        gnd_via(22.0, 44.0),
    ];

    let traces = vec![
        trace("VIN_28V", "F.Cu", 10.0, 10.0, 24.0, 10.0, 1.50),
        trace("VDD_3V3", "F.Cu", 28.0, 22.0, 40.0, 22.0, 0.40),
        trace("VDD_3V3", "F.Cu", 28.0, 22.0, 22.0, 22.0, 0.40),
        trace("VDD_3V3", "F.Cu", 22.0, 22.0, 22.0, 32.0, 0.40),
        trace("CAN_P", "F.Cu", 48.0, 28.0, 68.0, 28.0, 0.25),
        trace("CAN_N", "F.Cu", 48.0, 30.0, 68.0, 30.0, 0.25),
        trace("SPI_SCK", "F.Cu", 40.0, 36.0, 22.0, 36.0, 0.20),
        trace("SPI_MOSI", "F.Cu", 40.0, 39.0, 22.0, 39.0, 0.20),
        trace("GND", "In1.Cu", 10.0, 16.0, 24.0, 16.0, 1.00),
        trace("GND", "In1.Cu", 24.0, 16.0, 24.0, 44.0, 1.00),
        trace("GND", "In1.Cu", 22.0, 44.0, 44.0, 44.0, 1.00),
        trace("GND", "In1.Cu", 44.0, 44.0, 68.0, 44.0, 1.00),
        trace("GND", "In1.Cu", 68.0, 44.0, 68.0, 35.0, 1.00),
    ];

    Ok(Board {
        name: "stm32h7_flight_controller".to_owned(),
        version: PCB_SCHEMA_VERSION.to_owned(),
        outline: BoardOutline::rect(0.0, 0.0, 80.0, 60.0)?,
        stackup,
        nets,
        components,
        vias,
        traces,
        diff_pairs: vec![DiffPair {
            name: "CAN_FD".to_owned(),
            net_pos: "CAN_P".to_owned(),
            net_neg: "CAN_N".to_owned(),
            max_skew_mm: 0.25,
            target_zdiff_ohm: Some(120.0),
        }],
        rules: DrcRules::ipc_class3(),
    })
}
