use super::{UNITS, describe, kind, unit, units};

#[test]
fn every_unit_cancels_at_each_allowed_power() {
    let mut checked = 0;
    let mut expected = 0;
    for spec in &UNITS {
        assert!(spec.dims.iter().all(|axis| (-18..=18).contains(axis)));
        if spec.offset != 0.0 {
            continue;
        }
        expected += 13;
        for power in -6..=6 {
            let term = format!("{}^{power}", spec.name);
            let ratio = unit(&format!("{term}/{term}")).expect("representable ratio");
            assert_eq!(ratio.dims, [0; 5]);
            assert!((ratio.factor - 1.0).abs() < 1e-12);
            checked += 1;
        }
    }
    assert_eq!(checked, expected);
}

#[test]
fn single_table_drives_aliases_and_units_listing() {
    let listed: Vec<_> = units().collect();
    assert_eq!(listed.len(), UNITS.len());
    for (alias, canon) in [
        ("\u{00b5}m", "um"),
        ("\u{03bc}m", "um"),
        ("\u{00b0}", "deg"),
        ("inch", "in"),
        ("lbm", "lb"),
        ("\u{00b0}C", "degC"),
        ("\u{00b0}F", "degF"),
    ] {
        let a = unit(alias).expect(alias);
        let c = unit(canon).expect(canon);
        assert_eq!(a.dims, c.dims, "{alias}");
        assert!((a.factor - c.factor).abs() < 1e-12, "{alias}");
        assert!((a.offset - c.offset).abs() < 1e-12, "{alias}");
    }
}

#[test]
fn unrepresentable_units_are_rejected() {
    for (term, count) in [("m^6", 18), ("um^6", 18), ("mm^6", 911), ("mm^-6", 911)] {
        assert_eq!(unit(&vec![term; count].join("*")), None);
        assert!(unit(&vec![term; count - 1].join("*")).is_some());
    }
}

#[test]
fn compound_units_and_parentheses() {
    let density = unit("kg/m^3").expect("density");
    assert_eq!(density.dims, [-18, 6, 0, 0, 0]);
    assert!((density.factor - 1e-9).abs() < 1e-21);

    let stress = unit("N/mm^2").expect("stress");
    assert_eq!(Some(stress.dims), unit("MPa").map(|known| known.dims));
    assert!((stress.factor - 1e3).abs() < 1e-9);

    let trq = unit("(N*m)").expect("(N*m)");
    let nm = unit("Nm").expect("Nm");
    assert_eq!(trq.dims, nm.dims);
    assert!((trq.factor - nm.factor).abs() < 1e-9);

    let cond = unit("W/(m*K)").expect("W/(m*K)");
    assert_eq!(cond.dims, [6, 6, -18, -6, 0]);
    assert!((cond.factor - 1e3).abs() < 1e-9);

    let cond_dc = unit("W/(m*dC)").expect("W/(m*dC)");
    assert_eq!(cond_dc.dims, cond.dims);
    assert!((cond_dc.factor - cond.factor).abs() < 1e-9);

    let cp = unit("J/(kg*K)").expect("J/(kg*K)");
    assert_eq!(cp.dims[..4], [12, 0, -12, -6]);
    assert!((cp.factor - 1e6).abs() < 1e-6);

    assert_eq!(unit("mm/z"), None);
    assert_eq!(unit("W/()"), None);
    assert_eq!(unit("W/(m*K"), None);
    assert_eq!(unit("W/(m*K))"), None);
    assert_eq!(unit("*mm"), None);
    assert_eq!(unit("mm*"), None);
    assert_eq!(unit("mm**mm"), None);
}

#[test]
fn torque_and_energy_have_distinct_dims() {
    let nm = unit("Nm").expect("Nm");
    let nmm = unit("Nmm").expect("Nmm");
    let knm = unit("kNm").expect("kNm");
    let j = unit("J").expect("J");
    let kj = unit("kJ").expect("kJ");
    assert_eq!(nm.dims, nmm.dims);
    assert_eq!(nm.dims, knm.dims);
    assert_eq!(j.dims, kj.dims);
    assert_ne!(nm.dims, j.dims);
    assert_eq!(kind("torque"), Some(nm.dims));
    assert_eq!(kind("energy"), Some(j.dims));
    assert_eq!(describe(nm.dims), "torque");
    assert_eq!(describe(j.dims), "energy");
}

#[test]
fn affine_temperature_conversions_and_compound_rejection() {
    let c = unit("degC").expect("degC");
    let f = unit("degF").expect("degF");
    let k = unit("K").expect("K");
    let dc = unit("dC").expect("dC");
    let df = unit("dF").expect("dF");
    assert!(c.is_affine() && f.is_affine());
    assert!(!k.is_affine() && !dc.is_affine() && !df.is_affine());
    assert!((c.to_base(20.0) - 293.15).abs() < 1e-9);
    assert!((c.from_base(293.15) - 20.0).abs() < 1e-9);
    assert!((f.to_base(32.0) - 273.15).abs() < 1e-9);
    assert!((f.to_base(68.0) - 293.15).abs() < 1e-9);
    assert!((f.to_base(212.0) - 373.15).abs() < 1e-9);
    assert!((f.to_base(-40.0) - c.to_base(-40.0)).abs() < 1e-9);
    assert!((18.0 * df.factor - 10.0 * dc.factor).abs() < 1e-9);
    for bad in ["degC/degC", "degC^2", "W/(m*degC)", "degF*s", "(degC)"] {
        assert_eq!(unit(bad), None, "{bad} must be rejected");
    }
}

#[test]
fn core_engineering_units() {
    let psi = unit("psi").expect("psi");
    let ksi = unit("ksi").expect("ksi");
    let lbf = unit("lbf").expect("lbf");
    let inch = unit("inch").expect("inch");
    let lb = unit("lb").expect("lb");
    let cst = unit("cSt").expect("cSt");
    let mm2_s = unit("mm^2/s").expect("mm^2/s");
    let pa_s = unit("Pa*s").expect("Pa*s");
    let hz = unit("Hz").expect("Hz");
    let khz = unit("kHz").expect("kHz");
    let mhz = unit("MHz").expect("MHz");
    let lbf_in = unit("lbf*in").expect("lbf*in");
    let cm2 = unit("cm^2").expect("cm^2");
    let mm2 = unit("mm^2").expect("mm^2");

    assert_eq!(psi.dims, unit("MPa").expect("MPa").dims);
    assert!((ksi.factor - 1000.0 * psi.factor).abs() < 1e-9);
    assert!((lbf.factor / (inch.factor * inch.factor) - psi.factor).abs() < 1e-9);
    assert!((lb.factor - 0.453_592_37).abs() < 1e-12);
    assert_eq!(cst.dims, mm2_s.dims);
    assert!((cst.factor - mm2_s.factor).abs() < 1e-12);
    assert_eq!(pa_s.dims, [-6, 6, -6, 0, 0]);
    assert_eq!(hz.dims, [0, 0, -6, 0, 0]);
    assert!((khz.factor - 1e3 * hz.factor).abs() < 1e-9);
    assert!((mhz.factor - 1e6 * hz.factor).abs() < 1e-9);
    assert_eq!(lbf_in.dims, unit("Nm").expect("Nm").dims);
    assert!((cm2.factor - 100.0 * mm2.factor).abs() < 1e-9);
    assert_eq!(describe([6, 0, 0, 0, 6]), "length");
    assert_eq!(describe([12, 0, -12, -6, 6]), "mm^2*s^-2*K^-1");
}

#[test]
fn rad_matches_deg_and_turn_angles() {
    let rad = unit("rad").expect("rad unit");
    let deg = unit("deg").expect("deg unit");
    let turn = unit("turn").expect("turn unit");
    assert_eq!(rad.dims, deg.dims);
    assert!((rad.factor - 1.0).abs() < 1e-12);
    assert!((std::f64::consts::PI * rad.factor - 180.0 * deg.factor).abs() < 1e-12);
    assert!((std::f64::consts::TAU * rad.factor - turn.factor).abs() < 1e-12);
}
