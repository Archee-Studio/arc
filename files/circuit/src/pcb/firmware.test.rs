use std::collections::BTreeSet;

use super::{FirmwareTarget, generate_firmware_bundle};
use crate::pcb::{PcbEdge, PcbPort, PcbSpec, PcbThermalZone};

fn sample_spec() -> PcbSpec {
    PcbSpec {
        name: "ctrl_board".to_owned(),
        width_mm: 80.0,
        height_mm: 50.0,
        thickness_mm: 1.6,
        origin_mm: [0.0, 0.0],
        mounting_holes: Vec::new(),
        ports: vec![
            PcbPort {
                name: "usb0".to_owned(),
                kind: "usb_c".to_owned(),
                edge: PcbEdge::West,
                offset_mm: 20.0,
                width_mm: 9.2,
                height_mm: 3.5,
                z_offset_mm: 0.0,
            },
            PcbPort {
                name: "sensor_bus".to_owned(),
                kind: "i2c".to_owned(),
                edge: PcbEdge::North,
                offset_mm: 15.0,
                width_mm: 5.0,
                height_mm: 4.0,
                z_offset_mm: 0.0,
            },
            PcbPort {
                name: "flash_bus".to_owned(),
                kind: "spi".to_owned(),
                edge: PcbEdge::East,
                offset_mm: 25.0,
                width_mm: 6.0,
                height_mm: 4.0,
                z_offset_mm: 0.0,
            },
            PcbPort {
                name: "console".to_owned(),
                kind: "uart".to_owned(),
                edge: PcbEdge::South,
                offset_mm: 30.0,
                width_mm: 5.0,
                height_mm: 4.0,
                z_offset_mm: 0.0,
            },
            PcbPort {
                name: "fan0".to_owned(),
                kind: "pwm".to_owned(),
                edge: PcbEdge::North,
                offset_mm: 50.0,
                width_mm: 4.0,
                height_mm: 4.0,
                z_offset_mm: 0.0,
            },
        ],
        keepouts: Vec::new(),
        thermal_zones: vec![PcbThermalZone {
            name: "reg_vcore".to_owned(),
            x_mm: 40.0,
            y_mm: 25.0,
            width_mm: 10.0,
            height_mm: 10.0,
            power_w: 2.0,
            max_temp_c: 85.0,
        }],
        tallest_component_mm: 6.0,
    }
}

#[test]
fn assigns_deterministic_unique_pins_and_generates_all_targets() {
    let spec = sample_spec();
    let first = generate_firmware_bundle(&spec, "STM32H7");
    let second = generate_firmware_bundle(&spec, "STM32H7");
    assert_eq!(first, second);

    assert_eq!(first.board_name, "ctrl_board");
    assert_eq!(first.mcu_hint, "STM32H7");
    assert_eq!(first.pins.len(), 12);

    let nets: BTreeSet<&str> = first.pins.iter().map(|p| p.net.as_str()).collect();
    let gpios: BTreeSet<&str> = first.pins.iter().map(|p| p.gpio.as_str()).collect();
    assert_eq!(nets.len(), 12);
    assert_eq!(gpios.len(), 12);

    for expected in [
        "USB_DP",
        "USB_DM",
        "I2C_SDA",
        "I2C_SCL",
        "SPI_SCK",
        "SPI_MOSI",
        "SPI_MISO",
        "SPI_CS",
        "UART_TX",
        "UART_RX",
        "PWM_OUT",
        "THERM_ADC",
    ] {
        assert!(nets.contains(expected), "missing net {expected}");
        assert!(
            first
                .header_c
                .contains(&format!("#define PIN_{expected}_GPIO"))
        );
        assert!(
            first
                .pins_rs
                .contains(&format!("pub const {expected}_GPIO"))
        );
        assert!(first.pins_py.contains(&format!("{expected}_GPIO =")));
        assert!(first.wiring_markdown.contains(expected));
    }

    assert!(first.header_c.contains("#ifndef CTRL_BOARD_PINS_H"));
    assert!(first.header_c.contains("#define PIN_COUNT 12"));
    assert!(first.pins_rs.contains("pub const PIN_COUNT: usize = 12;"));
    assert!(first.pins_py.contains("PIN_COUNT = 12"));
    assert_eq!(FirmwareTarget::C.filename(), "pins.h");
    assert_eq!(FirmwareTarget::Rust.filename(), "pins.rs");
    assert_eq!(FirmwareTarget::MicroPython.filename(), "pins.py");
}

#[test]
fn handles_duplicate_buses_and_mcu_families() {
    let mut spec = sample_spec();
    spec.ports.push(PcbPort {
        name: "usb_aux".to_owned(),
        kind: "usb".to_owned(),
        edge: PcbEdge::East,
        offset_mm: 10.0,
        width_mm: 9.0,
        height_mm: 3.5,
        z_offset_mm: 0.0,
    });
    let esp = generate_firmware_bundle(&spec, "esp32-s3");
    assert!(esp.pins.iter().all(|p| p.gpio.starts_with("GPIO")));
    assert!(esp.pins.iter().any(|p| p.net == "USB_DP_1"));
    assert!(esp.pins.iter().any(|p| p.net == "USB_DM_1"));

    let rp = generate_firmware_bundle(&spec, "rp2040");
    assert!(
        rp.pins
            .iter()
            .all(|p| p.gpio.starts_with("GP") && !p.gpio.starts_with("GPIO"))
    );

    let generic = generate_firmware_bundle(&spec, "");
    assert_eq!(generic.mcu_hint, "generic_mcu");
    assert!(generic.pins.iter().all(|p| p.gpio.starts_with("PIN_")));
}
