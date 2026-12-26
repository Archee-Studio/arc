use super::super::steps::{AssyPart, RemoveDir, prove_disassembly};
use crate::vector::{Box3, V3};

fn box3(lx: f64, ly: f64, lz: f64, hx: f64, hy: f64, hz: f64) -> Box3 {
    Box3 {
        low: V3::new(lx, ly, lz),
        high: V3::new(hx, hy, hz),
    }
}

#[test]
fn disassembly_witness_reports_exact_axis_blocker_and_overlap() {
    let core = AssyPart::removable(
        "core",
        box3(0.0, 0.0, 0.0, 20.0, 20.0, 10.0),
        [RemoveDir::PosZ, RemoveDir::NegZ],
    );
    let top_cover = AssyPart::fixed("top_cover", box3(-2.0, 15.8, 12.0, 22.0, 30.0, 20.0));
    let bot_plate = AssyPart::fixed("bot_plate", box3(-2.0, -5.0, -10.0, 22.0, 25.0, -2.0));
    let report = prove_disassembly(&[core, top_cover, bot_plate]);
    assert!(!report.passed);
    assert_eq!(report.witnesses.len(), 1);
    let w = &report.witnesses[0];
    assert_eq!(w.part, "core");
    assert_eq!(w.best_axis, RemoveDir::PosZ);
    assert_eq!(w.best_axis_label, "+z");
    assert_eq!(w.blocker_count, 1);
    assert!(!w.is_sealed_cavity);
    assert_eq!(w.enclosing_body, None);
    assert_eq!(w.blockers[0].name, "top_cover");
    assert!(
        (w.overlap_mm - 4.2).abs() < 0.01,
        "overlap={}",
        w.overlap_mm
    );
    assert_eq!(w.blockers[0].u_axis, "x");
    assert_eq!(w.blockers[0].v_axis, "y");
    assert!((w.blockers[0].v_overlap_mm - 4.2).abs() < 0.01);
}

#[test]
fn disassembly_witness_detects_sealed_cavity_and_clears_on_pass() {
    let shell = AssyPart::fixed("shell", box3(0.0, 0.0, 0.0, 40.0, 40.0, 40.0));
    let core = AssyPart::removable(
        "core",
        box3(13.0, 13.0, 13.0, 27.0, 27.0, 27.0),
        RemoveDir::ALL,
    );
    let sealed = prove_disassembly(&[shell, core]);
    assert!(!sealed.passed);
    assert_eq!(sealed.witnesses.len(), 1);
    let w = &sealed.witnesses[0];
    assert_eq!(w.part, "core");
    assert!(w.is_aabb_enclosed);
    assert!(!w.is_sealed_cavity);
    assert_eq!(w.enclosing_body.as_deref(), Some("shell"));
    assert_eq!(w.blockers[0].name, "shell");
    assert!(
        (w.overlap_mm - 27.0).abs() < 0.01,
        "overlap={}",
        w.overlap_mm
    );

    let left = AssyPart::fixed("left", box3(0.0, 0.0, 0.0, 10.0, 20.0, 20.0));
    let right = AssyPart::fixed("right", box3(20.0, 0.0, 0.0, 30.0, 20.0, 20.0));
    let pin = AssyPart::removable(
        "pin",
        box3(10.0, 5.0, 5.0, 20.0, 15.0, 15.0),
        [RemoveDir::NegX, RemoveDir::PosX],
    )
    .with_clearance(1.5);
    let two_sided = prove_disassembly(&[left, right, pin]);
    assert!(!two_sided.passed);
    assert!(!two_sided.witnesses[0].is_aabb_enclosed);
    assert!(!two_sided.witnesses[0].is_sealed_cavity);
    assert_eq!(two_sided.witnesses[0].enclosing_body, None);
    assert!((two_sided.witnesses[0].overlap_mm - 16.5).abs() < 0.01);

    let base = AssyPart::fixed("base", box3(0.0, 0.0, 0.0, 40.0, 40.0, 10.0));
    let top = AssyPart::removable(
        "top",
        box3(5.0, 5.0, 10.0, 35.0, 35.0, 20.0),
        [RemoveDir::PosZ],
    );
    let clean = prove_disassembly(&[base, top]);
    assert!(clean.passed);
    assert!(clean.witnesses.is_empty());
}

#[test]
fn clearance_applies_transversely_without_blocking_flush_rear_face() {
    let base = AssyPart::fixed("base", box3(0.0, 0.0, 0.0, 20.0, 20.0, 10.0));
    let lid = AssyPart::removable(
        "lid",
        box3(5.0, 5.0, 10.0, 15.0, 15.0, 20.0),
        [RemoveDir::PosZ],
    )
    .with_clearance(1.5);
    assert!(prove_disassembly(&[base, lid]).passed);

    let pin = AssyPart::removable(
        "pin",
        box3(10.0, 5.0, 5.0, 20.0, 15.0, 15.0),
        [RemoveDir::PosX],
    )
    .with_clearance(1.5);
    let too_close = AssyPart::fixed("too_close", box3(20.0, 16.0, 5.0, 30.0, 20.0, 15.0));
    let blocked = prove_disassembly(&[pin.clone(), too_close]);
    assert!(!blocked.passed);
    assert!(
        blocked
            .issues
            .contains(&super::super::steps::DisassemblyIssue::TrappedPart)
    );

    let clear_rail = AssyPart::fixed("clear_rail", box3(20.0, 17.0, 5.0, 30.0, 20.0, 15.0));
    assert!(prove_disassembly(&[pin, clear_rail]).passed);
}

#[test]
fn aabb_enclosed_parts_emit_aabb_enclosed_instead_of_trapped_or_deadlock() {
    use super::super::steps::DisassemblyIssue;

    let housing = AssyPart::fixed("housing", box3(0.0, 0.0, 0.0, 60.0, 60.0, 60.0));
    let shaft_a = AssyPart::removable(
        "shaft_a",
        box3(10.0, 10.0, 10.0, 25.0, 25.0, 25.0),
        RemoveDir::ALL,
    );
    let shaft_b = AssyPart::removable(
        "shaft_b",
        box3(35.0, 10.0, 10.0, 50.0, 25.0, 25.0),
        RemoveDir::ALL,
    );
    let report = prove_disassembly(&[housing, shaft_a, shaft_b]);
    assert!(!report.passed);
    assert_eq!(report.issues, vec![DisassemblyIssue::AabbEnclosed]);
    assert!(report.witnesses.iter().all(|w| w.is_aabb_enclosed));
}
