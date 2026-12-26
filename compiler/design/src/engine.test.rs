use super::{Scale, read};
use crate::value::{Quantity, Value};

fn of(text: &str, size: f64) -> Value {
    let unit = arc_syntax::unit(text).expect("a unit");
    Value::Number(Quantity {
        base: size * unit.factor,
        dims: unit.dims,
        unit: Some(text.to_owned()),
        fit: None,
        worked: false,
    })
}

#[test]
fn units_reach_an_engine_in_its_own_scale() {
    let metres = |text: &str, size: f64| read::<f64>(&of(text, size), Scale::Metres);
    for (text, size, expected) in [
        ("mm", 50.0, 0.05),
        ("kN", 3.0, 3000.0),
        ("GPa", 210.0, 210e9),
        ("Nm", 8.0, 8.0),
        ("kg/m^3", 998.2, 998.2),
        ("bar", 2.0, 2e5),
        ("W", 50.0, 50.0),
    ] {
        let got = metres(text, size).expect("a number");
        assert!((got / expected - 1.0).abs() < 1e-12, "{text}: {got}");
    }
    let angle = read::<f64>(&of("deg", 120.0), Scale::Millimetres).expect("a number");
    assert!((angle - 120.0).abs() < 1e-12);
    let length = read::<f64>(&of("mm", 8.5), Scale::Millimetres).expect("a number");
    assert!((length - 8.5).abs() < 1e-12);
}

#[test]
fn a_field_refuses_the_wrong_kind_of_size() {
    for (ending, text) in super::ENDINGS {
        assert!(arc_syntax::unit(text).is_some(), "{ending}: {text}");
    }
    let height = Value::Record(vec![("height_m".to_owned(), of("kg", 3.0))]);
    let said = read::<serde_json::Value>(&height, Scale::Metres).unwrap_err();
    assert!(said.contains("`height_m` takes length, not mass"), "{said}");
}

#[test]
fn celsius_ending_subtracts_kelvin_offset_for_temperature_quantities() {
    let kelvin = Value::Record(vec![("inlet_temperature_C".to_owned(), of("K", 298.15))]);
    let parsed: serde_json::Value = read(&kelvin, Scale::Metres).expect("parsed");
    let got = parsed["inlet_temperature_C"].as_f64().expect("number");
    assert!((got - 25.0).abs() < 1e-9, "{got}");

    let plain = Value::Record(vec![(
        "inlet_temperature_C".to_owned(),
        Value::Number(Quantity {
            base: 25.0,
            dims: [0; 5],
            unit: None,
            fit: None,
            worked: false,
        }),
    )]);
    let parsed: serde_json::Value = read(&plain, Scale::Metres).expect("parsed");
    let got = parsed["inlet_temperature_C"].as_f64().expect("number");
    assert!((got - 25.0).abs() < 1e-9, "{got}");
}
