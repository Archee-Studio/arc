use super::{RouteRequest, route, segment_aabb_dist};
use crate::vector::{Box3, V3};

#[test]
fn segment_aabb_dist_detects_hit_and_clearance() {
    let obs = Box3 {
        low: V3::new(10.0, -5.0, -5.0),
        high: V3::new(20.0, 5.0, 5.0),
    };
    assert_eq!(
        segment_aabb_dist(V3::new(0.0, 0.0, 0.0), V3::new(30.0, 0.0, 0.0), &obs),
        0.0
    );
    let d = segment_aabb_dist(V3::new(0.0, 10.0, 0.0), V3::new(30.0, 10.0, 0.0), &obs);
    assert!((d - 5.0).abs() < 1e-9);
}

#[test]
fn route_avoids_blocking_wall_with_required_clearance() {
    let wall = Box3 {
        low: V3::new(15.0, -15.0, -15.0),
        high: V3::new(25.0, 15.0, 15.0),
    };
    let req = RouteRequest {
        start: V3::new(0.0, 0.0, 0.0),
        start_dir: V3::X,
        end: V3::new(40.0, 0.0, 0.0),
        end_dir: V3::X,
        pipe_radius: 2.0,
        bend_radius: 4.0,
        clearance: 2.0,
        step: 5.0,
        obstacles: vec![wall],
        padding: 20.0,
        octilinear: false,
        max_nodes: 100_000,
    };
    let res = route(&req).unwrap();
    assert!(res.waypoints.len() >= 3);
    assert!(res.min_obstacle_clearance >= 4.0 - 1e-9);
    assert!(res.to_sweep_spec(2.0, 4.0, 16).is_ok());
    assert_eq!(res.to_duct_points_m().len(), res.waypoints.len());
}
