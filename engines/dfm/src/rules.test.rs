use super::{
    DraftAngle, HoleDepthRatio, InternalFillet, Rule, SheetBendRadius, Undercut, WallThickness,
};
use crate::finding::Status;
use crate::fixture;

#[test]
fn wall_thickness_passes_and_fails() {
    let rule = WallThickness::new(2.0);
    let pass = rule
        .evaluate(&fixture::part_with_wall(2.5))
        .expect("a finite wall")
        .expect("one finding");
    assert_eq!(pass.status, Status::Pass);
    let fail = rule
        .evaluate(&fixture::part_with_wall(1.5))
        .expect("a finite wall")
        .expect("one finding");
    assert_eq!(fail.status, Status::Fail);
}

#[test]
fn internal_fillet_passes_and_fails() {
    let rule = InternalFillet::new(1.0);
    let pass = rule
        .evaluate(&fixture::part_with_fillet(1.5))
        .expect("a finite radius")
        .expect("one finding");
    assert_eq!(pass.status, Status::Pass);
    let fail = rule
        .evaluate(&fixture::part_with_fillet(0.5))
        .expect("a finite radius")
        .expect("one finding");
    assert_eq!(fail.status, Status::Fail);
}

#[test]
fn hole_depth_ratio_passes_and_fails() {
    let rule = HoleDepthRatio::new(8.0);
    let pass = rule
        .evaluate(&fixture::part_with_hole(5.0, 30.0))
        .expect("a positive diameter")
        .expect("one finding");
    assert_eq!(pass.status, Status::Pass);
    let fail = rule
        .evaluate(&fixture::part_with_hole(5.0, 50.0))
        .expect("a positive diameter")
        .expect("one finding");
    assert_eq!(fail.status, Status::Fail);
}

#[test]
fn draft_angle_passes_and_fails() {
    let rule = DraftAngle::new(1.0);
    let pass = rule
        .evaluate(&fixture::part_with_draft(2.0))
        .expect("a finite angle")
        .expect("one finding");
    assert_eq!(pass.status, Status::Pass);
    let fail = rule
        .evaluate(&fixture::part_with_draft(0.5))
        .expect("a finite angle")
        .expect("one finding");
    assert_eq!(fail.status, Status::Fail);
}

#[test]
fn undercut_passes_and_fails() {
    let rule = Undercut::new(10.0);
    let pass = rule
        .evaluate(&fixture::part_with_undercut(4.0))
        .expect("a finite area")
        .expect("one finding");
    assert_eq!(pass.status, Status::Pass);
    let fail = rule
        .evaluate(&fixture::part_with_undercut(12.0))
        .expect("a finite area")
        .expect("one finding");
    assert_eq!(fail.status, Status::Fail);
}

#[test]
fn sheet_bend_radius_passes_and_fails() {
    let rule = SheetBendRadius::new(1.0);
    let pass = rule
        .evaluate(&fixture::part_with_bend(1.5, 1.0))
        .expect("a positive thickness")
        .expect("one finding");
    assert_eq!(pass.status, Status::Pass);
    let fail = rule
        .evaluate(&fixture::part_with_bend(0.5, 1.0))
        .expect("a positive thickness")
        .expect("one finding");
    assert_eq!(fail.status, Status::Fail);
}

#[test]
fn a_rule_without_its_fact_yields_no_finding() {
    let empty = crate::part::Part::new("empty");
    let finding = WallThickness::new(2.0)
        .evaluate(&empty)
        .expect("an empty part is finite");
    assert!(finding.is_none());
}
