use super::Grid;
use crate::flat::{P2, Path2};
use acadrust::Handle;

#[test]
fn degenerate_line_grip_never_produces_nan() {
    let mut grid = Grid::default();
    let p = P2::new(5.0, 5.0);
    grid.add(Handle::new(1), Path2::Line(p, p));
    let grip = grid.grip(p).unwrap();
    assert!(grip.along.is_finite());
    assert_eq!(grip.along, 0.0);
}

#[test]
fn beside_finds_split_segments_along_a_boundary_piece() {
    let mut grid = Grid::default();
    grid.add(
        Handle::new(1),
        Path2::Line(P2::new(0.0, 0.0), P2::new(10.0, 0.0)),
    );
    grid.add(
        Handle::new(2),
        Path2::Line(P2::new(10.0, 0.0), P2::new(20.0, 0.0)),
    );
    let found = grid
        .beside(&Path2::Line(P2::new(0.0, 0.0), P2::new(20.0, 0.0)))
        .unwrap();
    assert!(found.contains(&Handle::new(1)));
    assert!(found.contains(&Handle::new(2)));
}
