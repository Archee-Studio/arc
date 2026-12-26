use super::{Name, ThreadKind, ThreadSide, UnifiedSeries, inside};

#[test]
fn a_designation_is_read_and_written_whole() {
    for (text, pitch, out) in [
        ("M10", 1.5, "M10"),
        ("M10", 1.0, "M10x1"),
        ("M10x1.5", 1.5, "M10x1.5"),
        ("M14 x 1.5 - LH - 6g", 1.5, "M14x1.5-6g-LH"),
        ("M20x2-5g6g", 2.0, "M20x2-5g6g"),
        ("M16xPh3P1.5-6H", 1.5, "M16xPh3P1.5-6H"),
        ("M80", 6.0, "M80"),
        ("M100", 6.0, "M100"),
        ("Tr20x4", 4.0, "Tr20x4"),
        ("Tr40x14(P7)LH-7e", 7.0, "Tr40x14P7LH-7e"),
    ] {
        let name = Name::read(text).unwrap();
        assert_eq!(name.write(pitch), out, "{text}");
    }
    for text in ["M10x", "Tr20", "M16xPh4P1.5", "M10-soft"] {
        assert_eq!(Name::read(text), None, "{text}");
    }
    assert_eq!(inside("6H"), Some(true));
    assert_eq!(inside("5g6g"), Some(false));
    assert_eq!(inside("2B"), Some(true));
    assert_eq!(inside("2A"), Some(false));
    assert_eq!(inside("8.8"), None);
}

#[test]
fn metric_coarse_extends_through_m100() {
    for size in [72.0, 76.0, 80.0, 85.0, 90.0, 95.0, 100.0] {
        let label = format!("M{size:.0}");
        let name = Name::read(&label).unwrap();
        assert_eq!(name.kind, ThreadKind::Metric);
        assert!((name.wide - size).abs() < 1e-9, "{label}");
        let row = name.coarse().unwrap();
        assert!((row.1 - 6.0).abs() < 1e-9, "{label}");
        assert!((row.2 - (size - 6.0)).abs() < 1e-9, "{label}");
    }
}

#[test]
fn pipe_threads_match_iso_228_and_iso_7() {
    let g_half = Name::read("G1/2").unwrap();
    assert_eq!(g_half.kind, ThreadKind::PipeG);
    assert!((g_half.wide - 20.955).abs() < 1e-3);
    let pitch = g_half.pitch.unwrap();
    assert!((pitch - 25.4 / 14.0).abs() < 1e-6);
    assert!((pitch - 1.814).abs() < 1e-3);
    let minor = g_half.minor(pitch, ThreadSide::Internal);
    assert!((minor - 18.631).abs() < 1e-2);
    assert_eq!(g_half.write(pitch), "G1/2");

    for (raw, kind, major, tpi) in [
        ("G1/8", ThreadKind::PipeG, 9.728, 28.0),
        ("G1/4", ThreadKind::PipeG, 13.157, 19.0),
        ("G3/8", ThreadKind::PipeG, 16.662, 19.0),
        ("G3/4", ThreadKind::PipeG, 26.441, 14.0),
        ("G1", ThreadKind::PipeG, 33.249, 11.0),
        ("G1-1/4", ThreadKind::PipeG, 41.910, 11.0),
        ("G1-1/2", ThreadKind::PipeG, 47.803, 11.0),
        ("G2", ThreadKind::PipeG, 59.614, 11.0),
        ("R1/2", ThreadKind::PipeR, 20.955, 14.0),
        ("Rp 3/8", ThreadKind::PipeRp, 16.662, 19.0),
        ("Rc1/4", ThreadKind::PipeRc, 13.157, 19.0),
    ] {
        let name = Name::read(raw).unwrap();
        assert_eq!(name.kind, kind, "{raw}");
        assert!((name.wide - major).abs() < 1e-3, "{raw}");
        assert!((name.pitch.unwrap() - 25.4 / tpi).abs() < 1e-6, "{raw}");
    }
    assert_eq!(Name::read("G1/2-A").unwrap().class.as_deref(), Some("A"));
    assert!(Name::read("G1/2-LH").unwrap().left);
}

#[test]
fn unified_inch_threads_convert_to_exact_mm() {
    for (raw, series, major_in, tpi) in [
        ("#4-40 UNC", UnifiedSeries::Unc, 0.112, 40.0),
        ("#6-32 UNC", UnifiedSeries::Unc, 0.138, 32.0),
        ("#8-32 UNC", UnifiedSeries::Unc, 0.164, 32.0),
        ("#10-24 UNC", UnifiedSeries::Unc, 0.190, 24.0),
        ("#10-32 UNF", UnifiedSeries::Unf, 0.190, 32.0),
        ("1/4-20 UNC", UnifiedSeries::Unc, 0.25, 20.0),
        ("5/16-18 UNC", UnifiedSeries::Unc, 0.3125, 18.0),
        ("3/8-16 UNC", UnifiedSeries::Unc, 0.375, 16.0),
        ("1/2-13 UNC", UnifiedSeries::Unc, 0.5, 13.0),
        ("5/8-11 UNC", UnifiedSeries::Unc, 0.625, 11.0),
        ("3/4-10 UNC", UnifiedSeries::Unc, 0.75, 10.0),
        ("1-8 UNC", UnifiedSeries::Unc, 1.0, 8.0),
        ("1/4-28 UNF", UnifiedSeries::Unf, 0.25, 28.0),
        ("1/2-20 UNF", UnifiedSeries::Unf, 0.5, 20.0),
        ("1/4-32 UNEF", UnifiedSeries::Unef, 0.25, 32.0),
        ("1/2 UNC", UnifiedSeries::Unc, 0.5, 13.0),
    ] {
        let name = Name::read(raw).unwrap();
        assert_eq!(name.kind, ThreadKind::Unified(series), "{raw}");
        assert!((name.wide - major_in * 25.4).abs() < 1e-6, "{raw}");
        assert!((name.pitch.unwrap() - 25.4 / tpi).abs() < 1e-6, "{raw}");
    }
    let classed = Name::read("1/4-20 UNC-2B").unwrap();
    assert_eq!(classed.class.as_deref(), Some("2B"));
    assert_eq!(classed.write(classed.pitch.unwrap()), "1/4-20 UNC-2B");
}

#[test]
fn npt_and_acme_threads_parse_with_standard_geometry() {
    for (raw, major_mm, tpi) in [
        ("1/8-27 NPT", 10.287, 27.0),
        ("1/4-18 NPT", 13.716, 18.0),
        ("3/8-18 NPT", 17.145, 18.0),
        ("1/2-14 NPT", 21.336, 14.0),
        ("3/4-14 NPT", 26.670, 14.0),
        ("1-11.5 NPT", 33.401, 11.5),
        ("1/2 NPT", 21.336, 14.0),
        ("1/4 NPTF", 13.716, 18.0),
    ] {
        let name = Name::read(raw).unwrap();
        assert!((name.wide - major_mm).abs() < 1e-3, "{raw}");
        assert!((name.pitch.unwrap() - 25.4 / tpi).abs() < 1e-6, "{raw}");
    }
    for (raw, major_in, tpi) in [
        ("1/2-10 ACME", 0.5, 10.0),
        ("3/4-6 ACME", 0.75, 6.0),
        ("1-5 ACME", 1.0, 5.0),
        ("ACME 1/2-10", 0.5, 10.0),
        ("ACME 1/2-10-2G-LH", 0.5, 10.0),
    ] {
        let name = Name::read(raw).unwrap();
        assert_eq!(name.kind, ThreadKind::Acme, "{raw}");
        assert!((name.wide - major_in * 25.4).abs() < 1e-6, "{raw}");
        let pitch = name.pitch.unwrap();
        assert!((pitch - 25.4 / tpi).abs() < 1e-6, "{raw}");
        assert!((name.minor(pitch, ThreadSide::Internal) - (name.wide - pitch)).abs() < 1e-6);
        assert!(name.minor(pitch, ThreadSide::External) < name.minor(pitch, ThreadSide::Internal));
    }
    let acme_mod = Name::read("ACME 1/2-10-2G-LH").unwrap();
    assert_eq!(acme_mod.class.as_deref(), Some("2G"));
    assert!(acme_mod.left);
}
