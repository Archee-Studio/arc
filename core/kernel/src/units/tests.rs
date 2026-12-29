use core::f64::consts::PI;

use crate::units::{DIM_STEP, Dims, Quantity, UnitError, parse_unit};

fn approx_eq(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn si8_constants_and_byte_roundtrip() {
    assert_eq!(DIM_STEP, 6);
    assert_eq!(Dims::FRACTURE_TOUGHNESS, Dims([-3, 6, -12, 0, 0, 0, 0, 0]));
    assert_ne!(Dims::TORQUE, Dims::ENERGY);
    assert_ne!(Dims::ANGULAR_VELOCITY, Dims::FREQUENCY);

    let bytes = Dims::FRACTURE_TOUGHNESS.to_le_bytes();
    assert_eq!(Dims::from_le_bytes(bytes), Dims::FRACTURE_TOUGHNESS);

    let torque_bytes = Dims::TORQUE.to_le_bytes();
    assert_eq!(Dims::from_le_bytes(torque_bytes), Dims::TORQUE);
}

#[test]
fn checked_dims_algebra_and_fractional_roots() {
    let m_half = Dims::LENGTH.checked_nth_root(2);
    assert_eq!(m_half, Some(Dims([3, 0, 0, 0, 0, 0, 0, 0])));

    let k_ic = m_half.and_then(|mh| Dims::PRESSURE.checked_mul(mh));
    assert_eq!(k_ic, Some(Dims::FRACTURE_TOUGHNESS));

    let impossible = Dims::LENGTH.try_nth_root(4);
    assert_eq!(
        impossible,
        Err(UnitError::NonExactRoot {
            dims: Dims::LENGTH,
            root: 4,
        })
    );

    let overflow = Dims::LENGTH.checked_pow_int(i16::MAX);
    assert_eq!(overflow, None);

    let zero_den = Dims::LENGTH.checked_pow_rational(1, 0);
    assert_eq!(zero_den, Err(UnitError::ZeroExponentDenominator));
}

#[test]
fn parse_all_required_compound_units() {
    let cases: [(&str, Dims, f64); 16] = [
        ("kg/m^3", Dims::DENSITY, 1.0),
        ("MPa*m^(1/2)", Dims::FRACTURE_TOUGHNESS, 1e6),
        ("kOhm", Dims::RESISTANCE, 1e3),
        ("mA", Dims::CURRENT, 1e-3),
        ("uF", Dims::CAPACITANCE, 1e-6),
        ("N*m", Dims::ENERGY, 1.0),
        ("rpm", Dims::ANGULAR_VELOCITY, 2.0 * PI / 60.0),
        ("degC", Dims::TEMPERATURE, 1.0),
        ("W/m^2/K", Dims::HEAT_TRANSFER_COEFF, 1.0),
        ("Hz", Dims::FREQUENCY, 1.0),
        ("V", Dims::VOLTAGE, 1.0),
        ("A", Dims::CURRENT, 1.0),
        ("bar", Dims::PRESSURE, 1e5),
        ("mm", Dims::LENGTH, 1e-3),
        ("rad", Dims::ANGLE, 1.0),
        ("deg", Dims::ANGLE, PI / 180.0),
    ];

    for (expr, expected_dims, expected_factor) in cases {
        let parsed = parse_unit(expr);
        assert!(parsed.is_ok(), "failed to parse {expr}");
        if let Ok(unit) = parsed {
            assert_eq!(unit.dims, expected_dims, "dims mismatch for {expr}");
            assert!(
                approx_eq(unit.factor, expected_factor, expected_factor * 1e-12),
                "factor mismatch for {expr}: got {}",
                unit.factor
            );
        }
    }
}

#[test]
fn display_roundtrips_through_parser() {
    let dims_list = [
        Dims::DIMENSIONLESS,
        Dims::DENSITY,
        Dims::FRACTURE_TOUGHNESS,
        Dims::HEAT_TRANSFER_COEFF,
        Dims::TORQUE,
        Dims::CAPACITANCE,
        Dims::FREQUENCY,
    ];
    for dims in dims_list {
        let text = dims.to_string();
        let parsed = parse_unit(&text);
        assert!(parsed.is_ok(), "failed to round-trip {text}");
        if let Ok(unit) = parsed {
            assert_eq!(unit.dims, dims);
            assert!(approx_eq(unit.factor, 1.0, 1e-15));
        }
    }
}

#[test]
fn cryo_lox_affine_temperature_rules() {
    let deg_c = parse_unit("degC");
    let deg_f = parse_unit("degF");
    let kelvin = parse_unit("K");
    let dk = parse_unit("dK");
    let df = parse_unit("dF");
    assert!(deg_c.is_ok() && deg_f.is_ok() && kelvin.is_ok() && dk.is_ok() && df.is_ok());
    let (Ok(deg_c), Ok(deg_f), Ok(kelvin), Ok(dk), Ok(df)) = (deg_c, deg_f, kelvin, dk, df) else {
        return;
    };

    let t_boil = Quantity::from_unit(-182.96, &deg_c);
    let t_subcool = Quantity::from_unit(-196.0, &deg_c);
    assert!(t_boil.is_ok() && t_subcool.is_ok());
    let (Ok(t_boil), Ok(t_subcool)) = (t_boil, t_subcool) else {
        return;
    };

    assert!(t_boil.is_affine);
    assert!(approx_eq(t_boil.base, 90.19, 1e-9));

    let bad_add = t_boil.checked_add(t_subcool);
    assert_eq!(bad_add, Err(UnitError::AffineAdd { dims: Dims::TEMPERATURE }));

    let delta = t_boil.checked_sub(t_subcool);
    assert!(delta.is_ok());
    if let Ok(d) = delta {
        assert!(!d.is_affine);
        assert_eq!(d.in_unit(&deg_c), Err(UnitError::MixedAffineLinear { dims: Dims::TEMPERATURE }));
        if let Ok(d_k) = d.in_unit(&dk) {
            assert!(approx_eq(d_k, 13.04, 1e-9));
        }
        if let Ok(d_f) = d.in_unit(&df) {
            assert!(approx_eq(d_f, 13.04 * 9.0 / 5.0, 1e-9));
        }
        let shifted = t_subcool.checked_add(d);
        assert!(shifted.is_ok());
        if let Ok(s) = shifted {
            assert!(s.is_affine);
            if let Ok(s_c) = s.in_unit(&deg_c) {
                assert!(approx_eq(s_c, -182.96, 1e-9));
            }
        }
    }

    if let Ok(t_f) = t_boil.in_unit(&deg_f) {
        assert!(approx_eq(t_f, -297.328, 1e-3));
    }
    if let Ok(t_k) = t_boil.in_unit(&kelvin) {
        assert!(approx_eq(t_k, 90.19, 1e-9));
    }

    assert!(parse_unit("degC/m").is_err());
    assert!(parse_unit("degC^2").is_err());
    assert_eq!(
        t_boil.checked_mul(t_subcool),
        Err(UnitError::AffineMulDiv { dims: Dims::TEMPERATURE })
    );
}

#[test]
fn turbopump_shaft_shear_dimensional_check() {
    let torque_unit = parse_unit("N*m/rad");
    let mm_unit = parse_unit("mm");
    let mpa_unit = parse_unit("MPa");
    let rad_unit = parse_unit("rad");
    assert!(torque_unit.is_ok() && mm_unit.is_ok() && mpa_unit.is_ok() && rad_unit.is_ok());
    let (Ok(torque_unit), Ok(mm_unit), Ok(mpa_unit), Ok(rad_unit)) =
        (torque_unit, mm_unit, mpa_unit, rad_unit)
    else {
        return;
    };

    let t = Quantity::from_unit(1200.0, &torque_unit);
    let r = Quantity::from_unit(25.0, &mm_unit);
    let rad = Quantity::from_unit(1.0, &rad_unit);
    assert!(t.is_ok() && r.is_ok() && rad.is_ok());
    let (Ok(t), Ok(r), Ok(rad)) = (t, r, rad) else {
        return;
    };

    let t_energy_equiv = t.checked_mul(rad);
    let r3 = r.checked_pow_int(3);
    assert!(t_energy_equiv.is_ok() && r3.is_ok());
    let (Ok(t_energy_equiv), Ok(r3)) = (t_energy_equiv, r3) else {
        return;
    };
    let tau = t_energy_equiv
        .scale(2.0 / PI)
        .and_then(|num| num.checked_div(r3));
    assert!(tau.is_ok());
    if let Ok(shear) = tau {
        assert_eq!(shear.dims, Dims::PRESSURE);
        if let Ok(mpa) = shear.in_unit(&mpa_unit) {
            assert!(approx_eq(mpa, 48.892_4, 1e-3));
        }
    }
}

#[test]
fn pcb_ohms_law_and_rc_time_constant() {
    let v_u = parse_unit("V");
    let r_u = parse_unit("kOhm");
    let ma_u = parse_unit("mA");
    let uf_u = parse_unit("uF");
    let s_u = parse_unit("s");
    assert!(v_u.is_ok() && r_u.is_ok() && ma_u.is_ok() && uf_u.is_ok() && s_u.is_ok());
    let (Ok(v_u), Ok(r_u), Ok(ma_u), Ok(uf_u), Ok(s_u)) = (v_u, r_u, ma_u, uf_u, s_u) else {
        return;
    };

    let v = Quantity::from_unit(3.3, &v_u);
    let r = Quantity::from_unit(10.0, &r_u);
    let c = Quantity::from_unit(4.7, &uf_u);
    assert!(v.is_ok() && r.is_ok() && c.is_ok());
    let (Ok(v), Ok(r), Ok(c)) = (v, r, c) else {
        return;
    };

    let i = v.checked_div(r);
    assert!(i.is_ok());
    if let Ok(curr) = i {
        assert_eq!(curr.dims, Dims::CURRENT);
        if let Ok(ma) = curr.in_unit(&ma_u) {
            assert!(approx_eq(ma, 0.33, 1e-12));
        }
    }

    let tau = r.checked_mul(c);
    assert!(tau.is_ok());
    if let Ok(rc) = tau {
        assert_eq!(rc.dims, Dims::TIME);
        if let Ok(secs) = rc.in_unit(&s_u) {
            assert!(approx_eq(secs, 0.047, 1e-12));
        }
    }
}

#[test]
fn rational_pow_handles_negative_odd_roots_and_avoids_intermediate_overflow() {
    let dims = Dims::LENGTH.checked_pow_rational(10_000, 3);
    assert_eq!(dims, Ok(Dims([20_000, 0, 0, 0, 0, 0, 0, 0])));

    let neg_vol = Quantity::new(-8.0, Dims::VOLUME, false);
    assert!(neg_vol.is_ok());
    if let Ok(q) = neg_vol {
        let root = q.checked_pow_rational(1, 3);
        assert!(root.is_ok());
        if let Ok(r) = root {
            assert_eq!(r.dims, Dims::LENGTH);
            assert!(approx_eq(r.base, -2.0, 1e-12));
        }
        let sq = q.checked_pow_rational(2, 3);
        assert!(sq.is_ok());
        if let Ok(r) = sq {
            assert_eq!(r.dims, Dims::AREA);
            assert!(approx_eq(r.base, 4.0, 1e-12));
        }
        let inv = q.checked_pow_rational(-1, 3);
        assert!(inv.is_ok());
        if let Ok(r) = inv {
            assert_eq!(r.dims, Dims([-6, 0, 0, 0, 0, 0, 0, 0]));
            assert!(approx_eq(r.base, -0.5, 1e-12));
        }
        let reduced = q.checked_pow_rational(2, 6);
        assert!(reduced.is_ok());
        if let Ok(r) = reduced {
            assert_eq!(r.dims, Dims::LENGTH);
            assert!(approx_eq(r.base, -2.0, 1e-12));
        }
        assert_eq!(q.checked_pow_rational(1, 2), Err(UnitError::NonFiniteValue));
    }

    let len = Quantity::new(16.0, Dims::LENGTH, false);
    if let Ok(q) = len {
        assert_eq!(
            q.checked_pow_rational(1, 4),
            Err(UnitError::NonExactRoot { dims: Dims::LENGTH, root: 4 })
        );
    }

    let neg_area = Quantity::new(-4.0, Dims::AREA, false);
    if let Ok(q) = neg_area {
        assert_eq!(q.checked_pow_rational(1, 2), Err(UnitError::NonFiniteValue));
    }

    let zero_len = Quantity::new(0.0, Dims::LENGTH, false);
    if let Ok(q) = zero_len {
        assert_eq!(q.checked_pow_rational(-1, 1), Err(UnitError::NonFiniteValue));
    }
}
