use arc_syntax::Lines as _;
use serde::{Deserialize, Serialize};

use super::PcbSpec;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirmwareTarget {
    C,
    Rust,
    MicroPython,
}

impl FirmwareTarget {
    #[must_use]
    pub const fn filename(self) -> &'static str {
        match self {
            Self::C => "pins.h",
            Self::Rust => "pins.rs",
            Self::MicroPython => "pins.py",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinAssignment {
    pub net: String,
    pub gpio: String,
    pub direction: String,
    pub bus: String,
    pub port_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirmwarePinMap {
    pub board_name: String,
    pub mcu_hint: String,
    pub pins: Vec<PinAssignment>,
    pub wiring_markdown: String,
    pub header_c: String,
    pub pins_rs: String,
    pub pins_py: String,
}

struct PinSpec {
    base_net: &'static str,
    direction: &'static str,
    bus: &'static str,
}

const USB_PINS: [PinSpec; 2] = [
    PinSpec {
        base_net: "USB_DP",
        direction: "bidir",
        bus: "usb",
    },
    PinSpec {
        base_net: "USB_DM",
        direction: "bidir",
        bus: "usb",
    },
];

const I2C_PINS: [PinSpec; 2] = [
    PinSpec {
        base_net: "I2C_SDA",
        direction: "bidir",
        bus: "i2c",
    },
    PinSpec {
        base_net: "I2C_SCL",
        direction: "out",
        bus: "i2c",
    },
];

const SPI_PINS: [PinSpec; 4] = [
    PinSpec {
        base_net: "SPI_SCK",
        direction: "out",
        bus: "spi",
    },
    PinSpec {
        base_net: "SPI_MOSI",
        direction: "out",
        bus: "spi",
    },
    PinSpec {
        base_net: "SPI_MISO",
        direction: "in",
        bus: "spi",
    },
    PinSpec {
        base_net: "SPI_CS",
        direction: "out",
        bus: "spi",
    },
];

const UART_PINS: [PinSpec; 2] = [
    PinSpec {
        base_net: "UART_TX",
        direction: "out",
        bus: "uart",
    },
    PinSpec {
        base_net: "UART_RX",
        direction: "in",
        bus: "uart",
    },
];

const PWM_PINS: [PinSpec; 1] = [PinSpec {
    base_net: "PWM_OUT",
    direction: "out",
    bus: "pwm",
}];

const ETH_PINS: [PinSpec; 3] = [
    PinSpec {
        base_net: "ETH_TXD",
        direction: "out",
        bus: "eth",
    },
    PinSpec {
        base_net: "ETH_RXD",
        direction: "in",
        bus: "eth",
    },
    PinSpec {
        base_net: "ETH_CLK",
        direction: "out",
        bus: "eth",
    },
];

const CAN_PINS: [PinSpec; 2] = [
    PinSpec {
        base_net: "CAN_TX",
        direction: "out",
        bus: "can",
    },
    PinSpec {
        base_net: "CAN_RX",
        direction: "in",
        bus: "can",
    },
];

const GPIO_PINS: [PinSpec; 1] = [PinSpec {
    base_net: "GPIO_SIG",
    direction: "bidir",
    bus: "gpio",
}];

const THERM_PINS: [PinSpec; 1] = [PinSpec {
    base_net: "THERM_ADC",
    direction: "in",
    bus: "adc",
}];

struct PinAllocator {
    prefix: &'static str,
    offset: usize,
    next_idx: usize,
}

impl PinAllocator {
    fn new(mcu_hint: &str) -> Self {
        let lower = mcu_hint.to_ascii_lowercase();
        if lower.contains("stm32") {
            Self {
                prefix: "PA",
                offset: 0,
                next_idx: 0,
            }
        } else if lower.contains("esp32") {
            Self {
                prefix: "GPIO",
                offset: 4,
                next_idx: 0,
            }
        } else if lower.contains("rp2040") || lower.contains("rp2350") || lower.contains("pico") {
            Self {
                prefix: "GP",
                offset: 0,
                next_idx: 0,
            }
        } else if lower.contains("nrf") {
            Self {
                prefix: "P0_",
                offset: 0,
                next_idx: 0,
            }
        } else {
            Self {
                prefix: "PIN_",
                offset: 0,
                next_idx: 0,
            }
        }
    }

    fn alloc(&mut self) -> String {
        let num = self.offset.saturating_add(self.next_idx);
        self.next_idx = self.next_idx.saturating_add(1);
        format!("{}{num}", self.prefix)
    }
}

fn classify_port(kind: &str, name: &str) -> &'static [PinSpec] {
    let k = kind.to_ascii_lowercase();
    let n = name.to_ascii_lowercase();
    if k.contains("usb") || n.contains("usb") {
        &USB_PINS
    } else if k.contains("i2c") || n.contains("i2c") {
        &I2C_PINS
    } else if k.contains("spi") || n.contains("spi") {
        &SPI_PINS
    } else if k.contains("uart") || k.contains("serial") || n.contains("uart") || n.contains("dbg")
    {
        &UART_PINS
    } else if k.contains("pwm") || k.contains("servo") || k.contains("fan") || n.contains("pwm") {
        &PWM_PINS
    } else if k.contains("rj45") || k.contains("eth") || n.contains("eth") {
        &ETH_PINS
    } else if k.contains("can") || n.contains("can") {
        &CAN_PINS
    } else {
        &GPIO_PINS
    }
}

fn sanitize_upper(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().max(4));
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_uppercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "BOARD".to_owned()
    } else if trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("B_{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

fn escape_str(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

fn unique_net(base: &str, bus_counts: &mut std::collections::BTreeMap<String, usize>) -> String {
    let entry = bus_counts.entry(base.to_owned()).or_insert(0);
    let current = *entry;
    *entry = entry.saturating_add(1);
    if current == 0 {
        base.to_owned()
    } else {
        format!("{base}_{current}")
    }
}

fn render_wiring_markdown(board_name: &str, mcu_hint: &str, pins: &[PinAssignment]) -> String {
    let mut out = String::new();
    out.line(format_args!("# Wiring Map: {board_name}"));
    out.push('\n');
    out.line(format_args!("MCU: `{mcu_hint}`"));
    out.line(format_args!("Total assigned pins: {}", pins.len()));
    out.push('\n');
    out.push_str("| Net | GPIO | Direction | Bus | Port |\n");
    out.push_str("| --- | --- | --- | --- | --- |\n");
    for pin in pins {
        out.line(format_args!(
            "| {} | {} | {} | {} | {} |",
            pin.net, pin.gpio, pin.direction, pin.bus, pin.port_name
        ));
    }
    out
}

fn render_header_c(board_name: &str, mcu_hint: &str, pins: &[PinAssignment]) -> String {
    let guard = format!("{}_PINS_H", sanitize_upper(board_name));
    let mut out = String::new();
    out.line(format_args!("#ifndef {guard}"));
    out.line(format_args!("#define {guard}"));
    out.push('\n');
    out.line(format_args!(
        "#define BOARD_NAME \"{}\"",
        escape_str(board_name)
    ));
    out.line(format_args!(
        "#define MCU_HINT \"{}\"",
        escape_str(mcu_hint)
    ));
    out.line(format_args!("#define PIN_COUNT {}", pins.len()));
    out.push('\n');
    for (idx, pin) in pins.iter().enumerate() {
        out.line(format_args!(
            "#define PIN_{}_GPIO \"{}\"",
            pin.net,
            escape_str(&pin.gpio)
        ));
        out.line(format_args!("#define PIN_{}_IDX {idx}", pin.net));
    }
    out.push('\n');
    out.line(format_args!("#endif"));
    out
}

fn render_pins_rs(board_name: &str, mcu_hint: &str, pins: &[PinAssignment]) -> String {
    let mut out = String::new();
    out.line(format_args!(
        "pub const BOARD_NAME: &str = \"{}\";",
        escape_str(board_name)
    ));
    out.line(format_args!(
        "pub const MCU_HINT: &str = \"{}\";",
        escape_str(mcu_hint)
    ));
    out.line(format_args!("pub const PIN_COUNT: usize = {};", pins.len()));
    out.push('\n');
    for (idx, pin) in pins.iter().enumerate() {
        out.line(format_args!(
            "pub const {}_GPIO: &str = \"{}\";",
            pin.net,
            escape_str(&pin.gpio)
        ));
        out.line(format_args!("pub const {}_IDX: usize = {idx};", pin.net));
    }
    out
}

fn render_pins_py(board_name: &str, mcu_hint: &str, pins: &[PinAssignment]) -> String {
    let mut out = String::new();
    out.line(format_args!("BOARD_NAME = \"{}\"", escape_str(board_name)));
    out.line(format_args!("MCU_HINT = \"{}\"", escape_str(mcu_hint)));
    out.line(format_args!("PIN_COUNT = {}", pins.len()));
    out.push('\n');
    for (idx, pin) in pins.iter().enumerate() {
        out.line(format_args!(
            "{}_GPIO = \"{}\"",
            pin.net,
            escape_str(&pin.gpio)
        ));
        out.line(format_args!("{}_IDX = {idx}", pin.net));
    }
    out
}

#[must_use]
pub fn generate_firmware_bundle(spec: &PcbSpec, mcu_hint: &str) -> FirmwarePinMap {
    let resolved_mcu = if mcu_hint.trim().is_empty() {
        "generic_mcu"
    } else {
        mcu_hint.trim()
    };
    let mut allocator = PinAllocator::new(resolved_mcu);
    let mut net_counts = std::collections::BTreeMap::new();
    let mut pins = Vec::new();

    for port in &spec.ports {
        let specs = classify_port(&port.kind, &port.name);
        for item in specs {
            pins.push(PinAssignment {
                net: unique_net(item.base_net, &mut net_counts),
                gpio: allocator.alloc(),
                direction: item.direction.to_owned(),
                bus: item.bus.to_owned(),
                port_name: port.name.clone(),
            });
        }
    }

    for zone in &spec.thermal_zones {
        for item in &THERM_PINS {
            pins.push(PinAssignment {
                net: unique_net(item.base_net, &mut net_counts),
                gpio: allocator.alloc(),
                direction: item.direction.to_owned(),
                bus: item.bus.to_owned(),
                port_name: zone.name.clone(),
            });
        }
    }

    let wiring_markdown = render_wiring_markdown(&spec.name, resolved_mcu, &pins);
    let header_c = render_header_c(&spec.name, resolved_mcu, &pins);
    let pins_rs = render_pins_rs(&spec.name, resolved_mcu, &pins);
    let pins_py = render_pins_py(&spec.name, resolved_mcu, &pins);

    FirmwarePinMap {
        board_name: spec.name.clone(),
        mcu_hint: resolved_mcu.to_owned(),
        pins,
        wiring_markdown,
        header_c,
        pins_rs,
        pins_py,
    }
}

#[cfg(test)]
#[path = "firmware.test.rs"]
mod tests;
