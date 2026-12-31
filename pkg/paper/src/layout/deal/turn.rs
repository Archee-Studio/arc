use arc_machine::Value;

use crate::project::view::camera::Camera;

fn quarters(angle: f64) -> i32 {
    let raw = (angle / std::f64::consts::FRAC_PI_2).round();
    if raw.is_finite() {
        let mut q = 0_i32;
        if raw > 0.0 {
            let mut cur = 0.0;
            while cur + 0.5 < raw && q < 16 {
                cur += 1.0;
                q += 1;
            }
            q.rem_euclid(4)
        } else {
            let mut cur = 0.0;
            while cur - 0.5 > raw && q > -16 {
                cur -= 1.0;
                q -= 1;
            }
            q.rem_euclid(4)
        }
    } else {
        0
    }
}

fn from_text(raw: &str, view_name: &str) -> Option<i32> {
    let (name, rest) = raw.split_once(':')?;
    if name.trim() != view_name {
        return None;
    }
    let cleaned = rest.trim().trim_end_matches("deg").trim();
    let deg: f64 = cleaned.parse().ok()?;
    Some(quarters(deg.to_radians()))
}

pub(crate) fn for_view(hint: Option<&Value>, view_name: &str) -> i32 {
    let Some(value) = hint else {
        return 0;
    };
    match value {
        Value::Text(raw) => from_text(raw, view_name).unwrap_or(0),
        Value::Record(fields) => {
            for (k, v) in fields {
                if k == view_name
                    && let Some(num) = v.number()
                {
                    return quarters(num.base);
                }
            }
            0
        }
        Value::List(items) => {
            for item in items {
                if let Some(raw) = item.text()
                    && let Some(q) = from_text(raw, view_name)
                {
                    return q;
                }
                if item.field("view").and_then(Value::text) == Some(view_name)
                    && let Some(num) = item.field("angle").and_then(Value::number)
                {
                    return quarters(num.base);
                }
            }
            0
        }
        _ => 0,
    }
}

pub(crate) fn rolled_camera(hint: Option<&Value>, view_name: &str, camera: Camera) -> Camera {
    let q = for_view(hint, view_name);
    if q == 0 {
        camera
    } else {
        camera.rolled(q)
    }
}

#[cfg(test)]
mod tests {
    use super::{for_view, quarters, rolled_camera};
    use crate::project::view::camera::Camera;
    use arc_machine::{Quantity, Value};

    #[test]
    fn quarters_normalizes_positive_and_negative_right_angles() {
        assert_eq!(quarters(std::f64::consts::FRAC_PI_2), 1);
        assert_eq!(quarters(-std::f64::consts::FRAC_PI_2), 3);
        assert_eq!(quarters(std::f64::consts::PI), 2);
        assert_eq!(quarters(0.0), 0);
    }

    #[test]
    fn record_turn_rolls_only_matching_view_camera() {
        let hint = Value::Record(vec![(
            "top".to_owned(),
            Value::Number(Quantity::turn(std::f64::consts::FRAC_PI_2)),
        )]);
        assert_eq!(for_view(Some(&hint), "top"), 1);
        assert_eq!(for_view(Some(&hint), "front"), 0);
        let Some(top) = Camera::named("top") else {
            return;
        };
        let rolled = rolled_camera(Some(&hint), "top", top);
        assert!((rolled.toward - top.toward).size() < 1e-9);
        assert!((rolled.right + top.up).size() < 1e-9);
        assert!((rolled.up - top.right).size() < 1e-9);
    }
}
