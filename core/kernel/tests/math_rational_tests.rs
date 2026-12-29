use arc_kernel::math::{Interval, MathError, Rational, f64_pow_rational, interval_pow_rational};

#[test]
fn rational_canonical_and_arithmetic() {
    let r_third = Rational::new(1, 3);
    let r_two_thirds = Rational::new(2, 3);
    let r_neg = Rational::new(-6, -9);
    let r_zero = Rational::new(0, -42);
    assert!(r_third.is_ok() && r_two_thirds.is_ok() && r_neg.is_ok() && r_zero.is_ok());
    let (Ok(third), Ok(two_thirds), Ok(neg), Ok(zero)) = (r_third, r_two_thirds, r_neg, r_zero)
    else {
        return;
    };

    assert_eq!(neg, two_thirds);
    assert_eq!(neg.num(), 2);
    assert_eq!(neg.den(), 3);
    assert!(zero.is_zero());
    assert!(zero.is_integer());
    assert_eq!(zero.num(), 0);
    assert_eq!(zero.den(), 1);
    assert_eq!(format!("{zero}"), "0");
    assert_eq!(format!("{two_thirds}"), "2/3");

    let sum = third.checked_add(two_thirds);
    assert_eq!(sum, Ok(Rational::from_int(1)));
    if let Ok(one) = sum {
        assert!(one.is_integer());
        assert_eq!(format!("{one}"), "1");
    }

    let diff = two_thirds.checked_sub(third);
    assert_eq!(diff, Ok(third));

    let prod = two_thirds.checked_mul(third);
    assert_eq!(prod, Rational::new(2, 9));

    let quot = two_thirds.checked_div(third);
    assert_eq!(quot, Ok(Rational::from_int(2)));

    let ten_thirds = Rational::new(10, 3);
    assert_eq!(ten_thirds.map(|r| format!("{r}")), Ok("10/3".to_owned()));
}

#[test]
fn rational_rejects_zero_den_div_zero_and_min_overflow() {
    assert_eq!(Rational::new(5, 0), Err(MathError::DivisionByZero));
    assert_eq!(Rational::new(0, 0), Err(MathError::DivisionByZero));
    assert!(Rational::new(i64::MIN, -1).is_err());

    let min_int = Rational::from_int(i64::MIN);
    assert!(min_int.checked_neg().is_err());

    let half = Rational::new(1, 2);
    assert!(half.is_ok());
    if let Ok(h) = half {
        assert_eq!(h.checked_div(Rational::ZERO), Err(MathError::DivisionByZero));
    }
}

#[test]
fn rational_ord_uses_i128_without_overflow() {
    let a = Rational::new(i64::MAX - 1, i64::MAX);
    let b = Rational::new(i64::MAX - 2, i64::MAX - 1);
    let c = Rational::new(i64::MIN, i64::MAX);
    let d = Rational::new(i64::MIN + 1, i64::MAX);
    assert!(a.is_ok() && b.is_ok() && c.is_ok() && d.is_ok());
    let (Ok(a), Ok(b), Ok(c), Ok(d)) = (a, b, c, d) else {
        return;
    };
    assert!(b < a);
    assert!(c < d);
    assert!(c < a);

    let r1 = Rational::new(1, 3);
    let r2 = Rational::new(2, 5);
    let r3 = Rational::new(1, 2);
    let r4 = Rational::new(2, 3);
    let r5 = Rational::new(4, 5);
    let r6 = Rational::new(10, 3);
    assert!(r1.is_ok() && r2.is_ok() && r3.is_ok() && r4.is_ok() && r5.is_ok() && r6.is_ok());
    let (Ok(r1), Ok(r2), Ok(r3), Ok(r4), Ok(r5), Ok(r6)) = (r1, r2, r3, r4, r5, r6) else {
        return;
    };
    assert!(r1 < r2 && r2 < r3 && r3 < r4 && r4 < r5 && r5 < r6);
}

#[test]
fn rational_to_f64_and_to_interval_enclosure() {
    let half = Rational::new(1, 2);
    let ten_thirds = Rational::new(10, 3);
    let neg_ten_thirds = Rational::new(-10, 3);
    assert!(half.is_ok() && ten_thirds.is_ok() && neg_ten_thirds.is_ok());
    let (Ok(half), Ok(ten_thirds), Ok(neg_ten_thirds)) = (half, ten_thirds, neg_ten_thirds) else {
        return;
    };

    assert_eq!(half.to_f64(), 0.5);
    let half_iv = half.to_interval();
    assert_eq!(half_iv.lo(), 0.5);
    assert_eq!(half_iv.hi(), 0.5);

    let t_f64 = ten_thirds.to_f64();
    assert!((t_f64 - 10.0 / 3.0).abs() < 1e-15);
    let t_iv = ten_thirds.to_interval();
    assert!(t_iv.lo() < 10.0 / 3.0 || (t_iv.lo() == (10.0_f64 / 3.0).next_down()));
    assert!(t_iv.hi() >= 10.0 / 3.0);
    assert!(t_iv.lo() < t_iv.hi());
    let three = Interval::point(3.0);
    if let Ok(three_iv) = three {
        assert!((t_iv * three_iv).contains(10.0));
    }

    let nt_iv = neg_ten_thirds.to_interval();
    assert!(nt_iv.lo() < nt_iv.hi());
    if let Ok(three_iv) = Interval::point(3.0) {
        assert!((nt_iv * three_iv).contains(-10.0));
    }
}

#[test]
fn rational_powers_iso_281_and_exact_roots() {
    let one_third = Rational::new(1, 3);
    let two_thirds = Rational::new(2, 3);
    let ten_thirds = Rational::new(10, 3);
    let half = Rational::new(1, 2);
    let neg_one_third = Rational::new(-1, 3);
    let four_fifths = Rational::new(4, 5);
    assert!(
        one_third.is_ok()
            && two_thirds.is_ok()
            && ten_thirds.is_ok()
            && half.is_ok()
            && neg_one_third.is_ok()
            && four_fifths.is_ok()
    );
    let (
        Ok(one_third),
        Ok(two_thirds),
        Ok(ten_thirds),
        Ok(half),
        Ok(neg_one_third),
        Ok(four_fifths),
    ) = (
        one_third,
        two_thirds,
        ten_thirds,
        half,
        neg_one_third,
        four_fifths,
    )
    else {
        return;
    };

    assert_eq!(f64_pow_rational(8.0, one_third), Ok(2.0));
    assert_eq!(f64_pow_rational(-8.0, one_third), Ok(-2.0));
    assert_eq!(f64_pow_rational(-8.0, two_thirds), Ok(4.0));
    assert_eq!(f64_pow_rational(-8.0, neg_one_third), Ok(-0.5));
    assert_eq!(f64_pow_rational(9.0, half), Ok(3.0));
    assert!(f64_pow_rational(-9.0, half).is_err());
    assert_eq!(
        f64_pow_rational(0.0, neg_one_third),
        Err(MathError::DivisionByZero)
    );

    let load_ratio = 120.0_f64 / 26.0_f64;
    let l10 = f64_pow_rational(load_ratio, ten_thirds);
    assert!(l10.is_ok());
    let Ok(l10_val) = l10 else {
        return;
    };
    let expected = (load_ratio.cbrt()).powi(10);
    assert!((l10_val - expected).abs() < 1e-12);

    let ratio_iv = Interval::point(load_ratio);
    assert!(ratio_iv.is_ok());
    if let Ok(base_iv) = ratio_iv {
        let l10_iv = interval_pow_rational(base_iv, ten_thirds);
        assert!(l10_iv.is_ok());
        if let Ok(iv) = l10_iv {
            assert!(iv.contains(l10_val));
            assert!(iv.width() < 1e-10);
            let cubed = interval_pow_rational(iv, Rational::from_int(3));
            let tenth = interval_pow_rational(base_iv, Rational::from_int(10));
            if let (Ok(c), Ok(t)) = (cubed, tenth) {
                assert!(c.overlaps(t));
            }
        }
    }

    if let Ok(eight_iv) = Interval::point(8.0) {
        let cbrt_iv = interval_pow_rational(eight_iv, one_third);
        assert!(cbrt_iv.is_ok());
        if let Ok(iv) = cbrt_iv {
            assert!(iv.contains(2.0));
            assert_eq!(iv.lo(), 2.0);
            assert_eq!(iv.hi(), 2.0);
        }
    }

    if let Ok(neg_iv) = Interval::new(-8.0, -1.0) {
        assert!(interval_pow_rational(neg_iv, half).is_err());
        let odd_iv = interval_pow_rational(neg_iv, one_third);
        assert!(odd_iv.is_ok());
        if let Ok(iv) = odd_iv {
            assert!(iv.contains(-2.0));
            assert!(iv.contains(-1.0));
        }
        let even_num_iv = interval_pow_rational(neg_iv, two_thirds);
        assert!(even_num_iv.is_ok());
        if let Ok(iv) = even_num_iv {
            assert!(iv.contains(1.0));
            assert!(iv.contains(4.0));
        }
    }

    if let Ok(straddle) = Interval::new(-8.0, 27.0) {
        let even_num = interval_pow_rational(straddle, two_thirds);
        assert!(even_num.is_ok());
        if let Ok(iv) = even_num {
            assert_eq!(iv.lo(), 0.0);
            assert!(iv.contains(9.0));
        }
    }

    if let Ok(b) = Interval::point(32.0) {
        let p = interval_pow_rational(b, four_fifths);
        assert!(p.is_ok());
        if let Ok(iv) = p {
            assert!(iv.contains(16.0));
        }
    }
}
