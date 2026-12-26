use super::{OrthoAngle, OrthoViewKind, project_ortho, sync_three_view_drag, unproject_drag};

#[test]
fn first_angle_side_drag_syncs_plan_y_and_keeps_z_invariant_on_plan() {
    let p = [10.0, 25.0, 40.0];
    let side = project_ortho(OrthoAngle::FirstAngleTcvn, 200.0, OrthoViewKind::Side, p);
    assert!((side[0] - 175.0).abs() < 1e-12);
    assert!((side[1] - 40.0).abs() < 1e-12);

    let d3 = unproject_drag(OrthoAngle::FirstAngleTcvn, OrthoViewKind::Side, [5.0, 12.0]);
    assert!((d3[0]).abs() < 1e-12);
    assert!((d3[1] + 5.0).abs() < 1e-12);
    assert!((d3[2] - 12.0).abs() < 1e-12);

    let z_only = sync_three_view_drag(
        OrthoAngle::FirstAngleTcvn,
        200.0,
        OrthoViewKind::Front,
        p,
        [0.0, 15.0],
    );
    assert!((z_only[5] - 10.0).abs() < 1e-12);
    assert!((z_only[6] - 25.0).abs() < 1e-12);
    assert!((z_only[4] - 55.0).abs() < 1e-12);
    assert!((z_only[8] - 55.0).abs() < 1e-12);
}
