use std::collections::BTreeMap;

use arc_eval::{
    BreakoutModeHint, DraftPartKind, EvalConfig, KnurlHint, RollingKind, Value, eval_part_source,
    extract_drafting_hints, lower_drafting_scene,
};

fn approx(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

#[test]
fn bolt_hex_and_thread_hints_from_arcl() {
    let src = r#"arcl 0.1.0

pub part HexBolt() {
    cad = Cad {
        whole: true,
        kind: "fastener",
        hex: 21 mm,
        hex_both: true,
        thread: "M12x1.75",
        thread_length: 28 mm,
        blind_cone: false
    }
    let shank = revolve(profile: [[0, 0], [6, 0], [6, 40], [0, 40]] mm, axis: [0, 0, 1], angle: 360 deg, material: "8.8", finish: "machined")
}
"#;
    let cfg = EvalConfig::default();
    let root = eval_part_source(src, "HexBolt", &[], &cfg);
    assert!(root.is_ok(), "eval failed: {root:?}");
    let Ok(root) = root else {
        return;
    };

    let hints = extract_drafting_hints(&root.fields);
    assert!(hints.whole);
    assert_eq!(hints.kind, DraftPartKind::Fastener);
    assert!(hints.hatch.is_none());

    assert!(hints.hex.is_some(), "expected hex hint");
    if let Some(hex) = hints.hex {
        assert!(approx(hex.across_flats_m, 0.021, 1e-12));
        assert!(hex.double_chamfered);
    }

    assert!(hints.thread.is_some(), "expected thread hint");
    if let Some(thread) = hints.thread {
        assert_eq!(thread.spec_name.as_deref(), Some("M12x1.75"));
        assert!(matches!(thread.major_d_m, Some(d) if approx(d, 0.012, 1e-12)));
        assert!(matches!(thread.pitch_m, Some(p) if approx(p, 0.00175, 1e-12)));
        assert!(matches!(thread.length_m, Some(l) if approx(l, 0.028, 1e-12)));
        assert!(!thread.internal);
        assert!(!thread.blind_cone);
    }
}

#[test]
fn helical_gear_hatch_slant_and_circles_from_arcl() {
    let src = r#"arcl 0.1.0

pub part HelicalGear() {
    cad = Cad {
        kind: "toothed",
        hatch: false,
        slant: 16.2 deg,
        circles: [460 mm, 432.5 mm],
        knurl: "diamond"
    }
    let blank = revolve(profile: [[40, 0], [230, 0], [230, 80], [40, 80]] mm, axis: [0, 0, 1], angle: 360 deg)
}
"#;
    let cfg = EvalConfig::default();
    let root_res = eval_part_source(src, "HelicalGear", &[], &cfg);
    assert!(root_res.is_ok(), "eval failed: {root_res:?}");
    let Ok(root) = root_res else {
        return;
    };

    let hints = extract_drafting_hints(&root.fields);
    assert!(!hints.whole);
    assert_eq!(hints.kind, DraftPartKind::Toothed);
    assert_eq!(hints.hatch, Some(false));
    assert_eq!(hints.knurl, Some(KnurlHint::Diamond));
    assert_eq!(hints.circles_m.len(), 2);
    assert!(matches!(hints.circles_m.first(), Some(c) if approx(*c, 0.46, 1e-12)));
    assert!(matches!(hints.circles_m.get(1), Some(c) if approx(*c, 0.4325, 1e-12)));

    assert!(hints.helix.is_some(), "expected helix hint");
    if let Some(helix) = hints.helix {
        assert!(approx(helix.slant_rad, 16.2_f64.to_radians(), 1e-12));
        assert!(!helix.is_worm);
    }
}

#[test]
fn bearing_rolling_taper_and_split_washer_hints() {
    let src = r#"arcl 0.1.0

pub part TaperBearing() {
    cad = Cad {
        kind: "bearing",
        rolling: "taper",
        slope: 12 deg
    }
}

pub part SpringWasher() {
    cad = Cad {
        kind: "washer",
        split: true
    }
}

pub part SealRing() {
    cad = Cad {
        kind: "seal",
        hatch: true
    }
}

pub part BearingSet() {
    let brg = TaperBearing()
    let wsh = SpringWasher()
    let oil_seal = SealRing()
}
"#;
    let cfg = EvalConfig::default();
    let root_res = eval_part_source(src, "BearingSet", &[], &cfg);
    assert!(root_res.is_ok(), "eval failed: {root_res:?}");
    let Ok(root) = root_res else {
        return;
    };

    let bodies = lower_drafting_scene(&root);
    let brg = bodies.iter().find(|b| b.path == "bearingset.brg");
    let wsh = bodies.iter().find(|b| b.path == "bearingset.wsh");
    let seal = bodies.iter().find(|b| b.path == "bearingset.oil_seal");

    assert!(brg.is_some());
    assert!(wsh.is_some());
    assert!(seal.is_some());

    if let Some(b) = brg {
        assert_eq!(b.hints.kind, DraftPartKind::Bearing);
        assert!(matches!(
            b.hints.rolling,
            Some(r) if r.kind == RollingKind::Taper && matches!(r.slope_rad, Some(s) if approx(s, 12.0_f64.to_radians(), 1e-12))
        ));
    }
    if let Some(w) = wsh {
        assert_eq!(w.hints.kind, DraftPartKind::Washer);
        assert!(w.hints.split_washer);
    }
    if let Some(s) = seal {
        assert_eq!(s.hints.kind, DraftPartKind::Seal);
        assert_eq!(s.hints.hatch, Some(true));
    }
}

#[test]
fn root_sheet_breakouts_media_and_downward_whole_inheritance() {
    let src = r#"arcl 0.1.0

pub part Pin() {
    cad = Cad {
        kind: "pin"
    }
    let body = revolve(profile: [[0, 0], [4, 0], [4, 20], [0, 20]] mm, axis: [0, 0, 1], angle: 360 deg)
}

pub part ShaftSubAsm() {
    cad = Cad {
        whole: true,
        kind: "turned"
    }
    let dowel = Pin()
    let shaft_body = revolve(profile: [[0, 0], [20, 0], [20, 120], [0, 120]] mm, axis: [0, 0, 1], angle: 360 deg)
}

pub part Housing() {
    cad = Cad {
        kind: "cast",
        thread: Thread {
            spec_name: "M16x2",
            length: 30 mm,
            internal: true,
            blind_cone: true
        }
    }
}

pub part GearboxAsm() {
    cad = Cad {
        sheet: Sheet {
            size: "A1",
            scale: "1:2",
            standard: "TCVN",
            language: "vi",
            views: ["front", "top", "section_aa"]
        },
        open: [
            Breakout {
                of: "housing",
                view: "front",
                polygon: [[0, 0], [120, 0], [120, 80], [0, 80]] mm,
                slice: 25 mm,
                exclude: ["shaft_asm", "fasteners"],
                mode: "local"
            }
        ],
        media: [
            Medium {
                kind: "oil",
                low: 12 mm,
                high: 48 mm,
                views: ["front", "section_aa"]
            }
        ]
    }
    let housing = Housing()
    let shaft_asm = ShaftSubAsm()
}
"#;
    let cfg = EvalConfig::default();
    let root_res = eval_part_source(src, "GearboxAsm", &[], &cfg);
    assert!(root_res.is_ok(), "eval failed: {root_res:?}");
    let Ok(root) = root_res else {
        return;
    };

    let bodies = lower_drafting_scene(&root);
    let paths: Vec<&str> = bodies.iter().map(|b| b.path.as_str()).collect();
    assert!(!paths.iter().any(|p| p.ends_with(".cad")));
    assert_eq!(
        paths,
        vec![
            "gearboxasm",
            "gearboxasm.housing",
            "gearboxasm.shaft_asm",
            "gearboxasm.shaft_asm.dowel",
            "gearboxasm.shaft_asm.dowel.body",
            "gearboxasm.shaft_asm.shaft_body",
        ]
    );

    let root_b = bodies.iter().find(|b| b.path == "gearboxasm");
    let housing_b = bodies.iter().find(|b| b.path == "gearboxasm.housing");
    let shaft_b = bodies.iter().find(|b| b.path == "gearboxasm.shaft_asm");
    let dowel_b = bodies.iter().find(|b| b.path == "gearboxasm.shaft_asm.dowel");
    let dowel_body_b = bodies.iter().find(|b| b.path == "gearboxasm.shaft_asm.dowel.body");
    let shaft_body_b = bodies.iter().find(|b| b.path == "gearboxasm.shaft_asm.shaft_body");

    assert!(root_b.is_some(), "missing root body");
    if let Some(r) = root_b {
        assert!(!r.hints.whole);
        assert!(r.hints.sheet.is_some(), "expected root sheet spec");
        if let Some(sheet) = &r.hints.sheet {
            assert_eq!(sheet.size, "A1");
            assert_eq!(sheet.scale_num, 1);
            assert_eq!(sheet.scale_den, 2);
            assert_eq!(sheet.standard, "TCVN");
            assert_eq!(sheet.language, "vi");
            assert!(sheet.decimal_comma);
            assert_eq!(sheet.views, vec!["front", "top", "section_aa"]);
        }

        assert_eq!(r.hints.breakouts.len(), 1);
        if let Some(br) = r.hints.breakouts.first() {
            assert_eq!(br.of.as_deref(), Some("housing"));
            assert_eq!(br.view.as_deref(), Some("front"));
            assert_eq!(br.polygon_2d_m.len(), 4);
            assert!(matches!(br.polygon_2d_m.get(2), Some([x, y]) if approx(*x, 0.12, 1e-12) && approx(*y, 0.08, 1e-12)));
            assert!(matches!(br.slice, Some(s) if approx(s, 0.025, 1e-12)));
            assert_eq!(br.exclude, vec!["shaft_asm", "fasteners"]);
            assert_eq!(br.mode, BreakoutModeHint::Local);
        }

        assert_eq!(r.hints.media.len(), 1);
        if let Some(m) = r.hints.media.first() {
            assert_eq!(m.kind, "oil");
            assert!(matches!(m.low_m, Some(l) if approx(l, 0.012, 1e-12)));
            assert!(matches!(m.high_m, Some(h) if approx(h, 0.048, 1e-12)));
            assert_eq!(m.views, vec!["front", "section_aa"]);
        }
    }

    if let Some(h) = housing_b {
        assert!(!h.hints.whole);
        assert!(h.hints.sheet.is_none());
        assert_eq!(h.hints.kind, DraftPartKind::Cast);
        assert!(matches!(
            h.hints.thread.as_ref(),
            Some(t) if t.internal && t.blind_cone && t.spec_name.as_deref() == Some("M16x2")
                && matches!(t.major_d_m, Some(d) if approx(d, 0.016, 1e-12))
                && matches!(t.pitch_m, Some(p) if approx(p, 0.002, 1e-12))
                && matches!(t.length_m, Some(l) if approx(l, 0.030, 1e-12))
        ));
    }

    for inherited in [shaft_b, dowel_b, dowel_body_b, shaft_body_b] {
        assert!(inherited.is_some(), "missing inherited child body");
        if let Some(b) = inherited {
            assert!(b.hints.whole, "expected whole=true inherited on {}", b.path);
            assert!(b.hints.sheet.is_none());
        }
    }
}

#[test]
fn worm_helix_and_wrong_units_are_safely_ignored() {
    let src = r#"arcl 0.1.0

pub part WormShaft() {
    cad = Cad {
        kind: "worm",
        helix: Helix {
            slant: 9.5 deg,
            pitch_d: 50 mm,
            throat_r: 32 mm
        },
        hex: 12 deg,
        slope: 4 mm
    }
}
"#;
    let cfg = EvalConfig::default();
    let root_res = eval_part_source(src, "WormShaft", &[], &cfg);
    assert!(root_res.is_ok(), "eval failed: {root_res:?}");
    let Ok(root) = root_res else {
        return;
    };
    let hints = extract_drafting_hints(&root.fields);
    assert_eq!(hints.kind, DraftPartKind::Worm);
    assert!(hints.hex.is_none());
    assert!(hints.rolling.is_none());
    assert!(hints.helix.is_some(), "expected helix hint");
    if let Some(helix) = hints.helix {
        assert!(helix.is_worm);
        assert!(approx(helix.slant_rad, 9.5_f64.to_radians(), 1e-12));
        assert!(matches!(helix.pitch_d_m, Some(d) if approx(d, 0.05, 1e-12)));
        assert!(matches!(helix.throat_r_m, Some(r) if approx(r, 0.032, 1e-12)));
    }
}

#[test]
fn missing_or_non_record_cad_returns_defaults() {
    let empty: BTreeMap<String, Value> = BTreeMap::new();
    let d = extract_drafting_hints(&empty);
    assert!(!d.whole);
    assert_eq!(d.kind, DraftPartKind::Part);
    assert!(d.hatch.is_none());
    assert!(d.hex.is_none());
    assert!(d.thread.is_none());
    assert!(d.helix.is_none());
    assert!(d.rolling.is_none());
    assert!(!d.split_washer);
    assert!(d.knurl.is_none());
    assert!(d.circles_m.is_empty());
    assert!(d.breakouts.is_empty());
    assert!(d.media.is_empty());
    assert!(d.sheet.is_none());

    let mut bad = BTreeMap::new();
    let _ = bad.insert("cad".to_owned(), Value::Bool(true));
    assert_eq!(extract_drafting_hints(&bad), d);
}

#[test]
fn root_cad_whole_propagates_through_every_descendant() {
    let src = r#"arcl 0.1.0

pub part Leaf() {
    cad = Cad { kind: "key" }
}

pub part Mid() {
    let k = Leaf()
}

pub part Root() {
    cad = Cad { whole: true }
    let m = Mid()
}
"#;
    let cfg = EvalConfig::default();
    let root_res = eval_part_source(src, "Root", &[], &cfg);
    assert!(root_res.is_ok(), "eval failed: {root_res:?}");
    let Ok(root) = root_res else {
        return;
    };
    let bodies = lower_drafting_scene(&root);
    assert_eq!(bodies.len(), 3);
    for b in &bodies {
        assert!(b.hints.whole, "expected whole=true on {}", b.path);
    }
}
