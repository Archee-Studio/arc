use arc_design::{Node, Quantity, Value};

use super::Written;

#[test]
fn angle_formats_degrees_without_length_wrapping() {
    let typed = Quantity {
        base: 7.125_f64.to_radians(),
        worked: false,
        ..Quantity::turn(7.125_f64.to_radians())
    };
    let root = Node::told(
        "revolve",
        "part".to_owned(),
        vec![("draft", Value::Number(typed))],
    );
    let written = Written::new(&root);
    assert_eq!(written.angle(7.0), "7\u{b0}");
    assert_eq!(written.angle(5.0), "5\u{b0}");
    assert_eq!(written.angle(2.5), "2.5\u{b0}");
    assert_eq!(written.angle(1.25), "1.25\u{b0}");
    assert_eq!(written.angle(7.125), "7.125\u{b0}");
    assert_eq!(written.angle(0.0), "0\u{b0}");
    assert_eq!(written.angle(-0.0), "0\u{b0}");
    assert_eq!(written.angle(-3.5), "-3.5\u{b0}");
    assert_eq!(written.angle(0.0005), "0.0005\u{b0}");
}
