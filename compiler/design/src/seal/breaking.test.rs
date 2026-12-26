use super::{EnvelopeMm, PortKind, SemverImpact, classify_breaking, extract_port_signatures};

#[test]
fn patch_when_only_internal_let_and_order_change() {
    let old = "arc 0.1.0\n\npart alpha {\n  in width = 10 mm\n  in height = 20 mm\n  let inner = width + 1 mm\n  area = inner * height\n}\n";
    let new = "arc 0.1.0\n\npart alpha {\n  in height = 20 mm\n  in width = 10 mm\n  let inner = width + 2 mm\n  area = inner * height\n}\n";
    let report = classify_breaking(old, new, None, None).unwrap();
    assert_eq!(report.impact, SemverImpact::Patch);
    assert!(report.changes.is_empty(), "{report:?}");
}

#[test]
fn minor_for_added_part_optional_input_or_output() {
    let old = "arc 0.1.0\n\npart alpha {\n  in width = 10 mm\n  span = width\n}\n";
    let new = "arc 0.1.0\n\npart alpha {\n  in width = 10 mm\n  in margin = 2 mm\n  span = width\n  extra = margin\n}\n\npart beta {\n  in length = 5 mm\n}\n";
    let report = classify_breaking(old, new, None, None).unwrap();
    assert_eq!(report.impact, SemverImpact::Minor);
    assert!(report.changes.len() >= 3, "{report:?}");
    let json = serde_json::to_string(&report).unwrap();
    assert!(json.contains("\"impact\":\"minor\""), "{json}");
}

#[test]
fn major_for_removed_part_required_input_fit_and_join_changes() {
    let old = "arc 0.1.0\n\npart alpha {\n  in dia = 20 mm h7\n  in length = 50 mm\n  join a, b on a\n}\n\npart beta {\n  in size = 10 mm\n}\n";
    let new = "arc 0.1.0\n\npart alpha {\n  in dia = 20 mm g6\n  in length = 50 mm\n  in must_give: mm\n  join a, c on a\n}\n";
    let report = classify_breaking(old, new, None, None).unwrap();
    assert_eq!(report.impact, SemverImpact::Major);
    assert!(
        report
            .changes
            .iter()
            .any(|c| c.part == "beta" && c.reason == "part removed")
    );
    assert!(
        report
            .changes
            .iter()
            .any(|c| c.member.as_deref() == Some("dia") && c.reason == "fit changed")
    );
    assert!(
        report
            .changes
            .iter()
            .any(|c| c.member.as_deref() == Some("must_give")
                && c.reason == "required input added")
    );
    assert!(
        report
            .changes
            .iter()
            .any(|c| c.member.as_deref() == Some("join:a,b on a"))
    );
    let json = serde_json::to_string(&report).unwrap();
    assert!(json.contains("\"impact\":\"major\""), "{json}");
}

#[test]
fn major_when_envelope_grows_beyond_tolerance() {
    let src = "arc 0.1.0\n\npart alpha {\n  in width = 10 mm\n}\n";
    let before = EnvelopeMm {
        min: [0.0, 0.0, 0.0],
        max: [10.0, 20.0, 30.0],
    };
    let same = EnvelopeMm {
        min: [1.0, 1.0, 1.0],
        max: [11.0, 21.0, 31.0],
    };
    let bigger = EnvelopeMm {
        min: [0.0, 0.0, 0.0],
        max: [10.5, 20.0, 30.0],
    };
    assert_eq!(
        classify_breaking(src, src, Some(&before), Some(&same))
            .unwrap()
            .impact,
        SemverImpact::Patch
    );
    let report = classify_breaking(src, src, Some(&before), Some(&bigger)).unwrap();
    assert_eq!(report.impact, SemverImpact::Major);
    assert!(report.changes.iter().any(|c| c.reason.contains("X axis")));
}

#[test]
fn extracts_ports_deterministically_and_serializes_json() {
    let src = "arc 0.1.0\n\npart alpha {\n  in d = 12 mm h6\n  out = d\n  join a, b on a\n}\n";
    let ports = extract_port_signatures(src).unwrap();
    assert_eq!(ports.len(), 3);
    assert_eq!(ports[0].kind, PortKind::Input);
    assert_eq!(ports[0].unit.as_deref(), Some("mm"));
    assert_eq!(ports[0].fit.as_deref(), Some("h6"));
    assert_eq!(ports[1].kind, PortKind::Output);
    assert_eq!(ports[2].kind, PortKind::Join);

    let report = classify_breaking(src, src, None, None).unwrap();
    let json = serde_json::to_string(&report).unwrap();
    assert!(json.contains("\"impact\":\"patch\""), "{json}");
}

#[test]
fn rejects_nan_inverted_and_removed_envelopes_as_major() {
    let src = "arc 0.1.0\n\npart alpha {\n  in width = 10 mm\n}\n";
    let valid = EnvelopeMm {
        min: [0.0, 0.0, 0.0],
        max: [10.0, 20.0, 30.0],
    };
    let nan_env = EnvelopeMm {
        min: [f64::NAN, 0.0, 0.0],
        max: [10.0, 20.0, 30.0],
    };
    let inverted = EnvelopeMm {
        min: [10.0, 0.0, 0.0],
        max: [0.0, 20.0, 30.0],
    };
    assert_eq!(
        classify_breaking(src, src, Some(&valid), Some(&nan_env))
            .unwrap()
            .impact,
        SemverImpact::Major
    );
    assert_eq!(
        classify_breaking(src, src, Some(&valid), Some(&inverted))
            .unwrap()
            .impact,
        SemverImpact::Major
    );
    assert_eq!(
        classify_breaking(src, src, Some(&valid), None)
            .unwrap()
            .impact,
        SemverImpact::Major
    );
    assert!(super::opt_f64_differs(Some(f64::NAN), Some(10.0)));
    assert!(super::opt_f64_differs(
        Some(f64::INFINITY),
        Some(f64::INFINITY)
    ));
}

#[test]
fn captures_convert_tolerance_metadata_when_and_join_ordering() {
    let conv = "arc 0.1.0\n\npart alpha {\n  about = \"doc\"\n  cad = { views = [\"front\"] }\n  dossier = { layout = \"plain\" }\n  in span = 1 in as mm\n}\n";
    let ports = extract_port_signatures(conv).unwrap();
    assert_eq!(ports.len(), 1);
    assert_eq!(ports[0].unit.as_deref(), Some("mm"));
    assert!((ports[0].nominal.unwrap() - 25.4).abs() < 1e-6);
    assert!((ports[0].nominal_mm.unwrap() - 25.4).abs() < 1e-6);

    let tol_old = "arc 0.1.0\n\npart alpha {\n  in d = 10 mm +- 0.05 mm\n}\n";
    let tol_new = "arc 0.1.0\n\npart alpha {\n  in d = 10 mm +- 2 mm\n}\n";
    let tol_rep = classify_breaking(tol_old, tol_new, None, None).unwrap();
    assert_eq!(tol_rep.impact, SemverImpact::Major);
    assert!(
        tol_rep
            .changes
            .iter()
            .any(|c| c.reason == "tolerance changed")
    );

    let when_old =
        "arc 0.1.0\n\npart alpha {\n  in flag = true\n  when flag {\n    out = 10 mm\n  }\n}\n";
    let when_new =
        "arc 0.1.0\n\npart alpha {\n  in flag = true\n  when not flag {\n    out = 10 mm\n  }\n}\n";
    assert_eq!(
        classify_breaking(when_old, when_new, None, None)
            .unwrap()
            .impact,
        SemverImpact::Major
    );

    let joins_a = "arc 0.1.0\n\npart alpha {\n  join a, b on a { at = 1 mm, flip = true }\n  join a, b on a { at = 2 mm, flip = false }\n}\n";
    let joins_b = "arc 0.1.0\n\npart alpha {\n  join a, b on a { flip = false, at = 2 mm }\n  join a, b on a { flip = true, at = 1 mm }\n}\n";
    assert_eq!(
        classify_breaking(joins_a, joins_b, None, None)
            .unwrap()
            .impact,
        SemverImpact::Patch
    );

    let join_when_a =
        "arc 0.1.0\n\npart alpha {\n  in flag = true\n  when flag {\n    join a, b on a\n  }\n}\n";
    let join_when_b = "arc 0.1.0\n\npart alpha {\n  in flag = true\n  when not flag {\n    join a, b on a\n  }\n}\n";
    assert_eq!(
        classify_breaking(join_when_a, join_when_b, None, None)
            .unwrap()
            .impact,
        SemverImpact::Major
    );

    let req_old = "arc 0.1.0\n\npart alpha {\n  in x: length\n}\n";
    let req_new = "arc 0.1.0\n\npart alpha {\n  in x: length = none\n}\n";
    let req_rep = classify_breaking(req_old, req_new, None, None).unwrap();
    assert_eq!(req_rep.impact, SemverImpact::Minor);
    assert!(
        req_rep
            .changes
            .iter()
            .any(|c| c.reason == "input became optional")
    );
}
