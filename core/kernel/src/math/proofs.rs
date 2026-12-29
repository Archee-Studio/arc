use crate::math::Interval;

#[kani::proof]
fn verify_interval_next_down_up_total() {
    let x: f64 = kani::any();
    kani::assume(!x.is_nan());
    assert!(x.next_down() <= x);
    assert!(x <= x.next_up());
}

#[kani::proof]
fn verify_interval_add_sound() {
    let lo1: f64 = kani::any();
    let hi1: f64 = kani::any();
    let lo2: f64 = kani::any();
    let hi2: f64 = kani::any();
    let a: f64 = kani::any();
    let b: f64 = kani::any();
    kani::assume((1.0..=2.0).contains(&lo1) && (1.0..=2.0).contains(&hi1) && lo1 <= hi1);
    kani::assume((1.0..=2.0).contains(&lo2) && (1.0..=2.0).contains(&hi2) && lo2 <= hi2);
    kani::assume(lo1 <= a && a <= hi1 && lo2 <= b && b <= hi2);
    let r1 = Interval::new(lo1, hi1);
    let r2 = Interval::new(lo2, hi2);
    assert!(r1.is_ok());
    assert!(r2.is_ok());
    if let (Ok(i1), Ok(i2)) = (r1, r2) {
        let sum = i1 + i2;
        assert!(sum.lo() <= sum.hi());
        assert!(sum.contains(a + b));
    }
}

#[kani::proof]
fn verify_interval_sub_sound() {
    let lo1: f64 = kani::any();
    let hi1: f64 = kani::any();
    let lo2: f64 = kani::any();
    let hi2: f64 = kani::any();
    let a: f64 = kani::any();
    let b: f64 = kani::any();
    kani::assume((1.0..=2.0).contains(&lo1) && (1.0..=2.0).contains(&hi1) && lo1 <= hi1);
    kani::assume((1.0..=2.0).contains(&lo2) && (1.0..=2.0).contains(&hi2) && lo2 <= hi2);
    kani::assume(lo1 <= a && a <= hi1 && lo2 <= b && b <= hi2);
    let r1 = Interval::new(lo1, hi1);
    let r2 = Interval::new(lo2, hi2);
    assert!(r1.is_ok());
    assert!(r2.is_ok());
    if let (Ok(i1), Ok(i2)) = (r1, r2) {
        let diff = i1 - i2;
        assert!(diff.lo() <= diff.hi());
        assert!(diff.contains(a - b));
    }
}

#[kani::proof]
fn verify_interval_hull_contains_inputs() {
    let lo1: f64 = kani::any();
    let hi1: f64 = kani::any();
    let lo2: f64 = kani::any();
    let hi2: f64 = kani::any();
    kani::assume(lo1.is_finite() && hi1.is_finite() && lo1 <= hi1);
    kani::assume(lo2.is_finite() && hi2.is_finite() && lo2 <= hi2);
    let r1 = Interval::new(lo1, hi1);
    let r2 = Interval::new(lo2, hi2);
    assert!(r1.is_ok());
    assert!(r2.is_ok());
    if let (Ok(i1), Ok(i2)) = (r1, r2) {
        let h = i1.hull(i2);
        assert!(h.lo() <= h.hi());
        assert!(h.contains_interval(i1));
        assert!(h.contains_interval(i2));
    }
}
