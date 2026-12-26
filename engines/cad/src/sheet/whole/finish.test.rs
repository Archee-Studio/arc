use super::ra;
use arc_design::Quantity;

#[test]
fn a_finer_fit_takes_a_finer_surface() {
    let of = |base: f64, fit: &str, hole: bool| {
        let fit = Some(fit.to_owned());
        ra((
            hole,
            &Quantity {
                fit,
                ..Quantity::length(base)
            },
        ))
    };
    assert_eq!(of(50.0, "k6", false), Some(0.8));
    assert_eq!(of(75.0, "H7", true), Some(1.6));
    assert_eq!(of(60.0, "H7/k6", false), Some(0.8));
    assert_eq!(of(100.0, "h8", false), Some(3.2));
    assert_eq!(ra((false, &Quantity::length(50.0))), None);
}
