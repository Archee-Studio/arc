use super::{Mark, middles, read};
use crate::value::{Quantity, Value};

#[test]
fn discriminant_uses_squared_tolerance_and_rejects_negative_disc_radius() {
    let gap = 0.01;
    let a = Mark::Disc {
        at: (0.0, 0.0),
        r: 1.0,
    };
    let b = Mark::Disc {
        at: (2.0 + gap, 0.0),
        r: 1.0,
    };
    assert!(middles(&a, &b, 0.0).is_empty());

    let ok_b = Mark::Disc {
        at: (2.0 + 1e-9, 0.0),
        r: 1.0,
    };
    assert_eq!(middles(&a, &ok_b, 0.0).len(), 2);

    let neg = Value::Record(vec![
        (
            "at".to_owned(),
            Value::List(vec![
                Value::Number(Quantity::length(0.0)),
                Value::Number(Quantity::length(0.0)),
            ]),
        ),
        ("r".to_owned(), Value::Number(Quantity::length(-5.0))),
    ]);
    assert!(read(&neg).is_err());
}
