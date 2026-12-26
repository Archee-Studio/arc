use super::Interval;
use super::upper;
use num_rational::BigRational;

#[test]
fn broadphase_upper_encloses_exact_difference() {
    for high in [0., f64::MIN_POSITIVE, 0.05, 0.1, 1., 1e16, -1e16, f64::MAX] {
        for gap in [0., 0.05, 0.1, 0.3, 1., 1e16] {
            let exact =
                BigRational::from_float(high).unwrap() - BigRational::from_float(gap).unwrap();
            let up = upper(high, gap);
            assert!(up == f64::INFINITY || BigRational::from_float(up).unwrap() >= exact);
        }
    }
    let a = Interval { lo: 0., hi: 1. };
    let b = Interval {
        lo: 1f64.next_up(),
        hi: 2.,
    };
    assert!(!a.separated(b, 0.));
    assert!(a.separated(b, 0.05));
}
