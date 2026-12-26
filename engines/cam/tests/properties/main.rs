#![expect(
    clippy::as_conversions,
    clippy::indexing_slicing,
    reason = "a test turns short ring counts into lengths and indexes its own generated moves"
)]

use std::f64::consts::{PI, TAU};

use arc_cam::PartId;
use arc_cam::Stock;
use arc_cam::Toolpath;
use arc_cam::cnc::{
    Circle, CncError, GrblPost, Hole, PocketParams, Region, VerifyProgram, VerifyReport,
    distance_to_ring, pocket_toolpath, point_in_ring, post_grbl, signed_area, verify_gcode,
};
use arc_cam::geom::{Bounds2, Point2, Point3};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;

const TOLERANCE: f64 = 1e-6;
const PROGRAM_TOLERANCE: f64 = 1e-3;
const RAPID_FEED: f64 = 3000.0;
const SEED: u64 = 0xCA3_5EED;

#[derive(Debug, Clone)]
struct Fixture {
    region: Region,
    stock: Stock,
    params: PocketParams,
}

impl Fixture {
    fn post(&self, path: &Toolpath) -> Result<String, CncError> {
        post_grbl(
            path,
            &GrblPost {
                spindle_rpm: Some(12_000),
                feed: Some(self.params.feed),
                plunge_feed: Some(self.params.plunge_feed),
            },
        )
    }

    fn program(&self) -> Result<(Toolpath, String), CncError> {
        let path = self.toolpath()?;
        let text = self.post(&path)?;
        Ok((path, text))
    }

    fn toolpath(&self) -> Result<Toolpath, CncError> {
        pocket_toolpath(&self.region, &self.params, part("path"), part("pocket"))
    }

    fn report(&self, text: &str) -> Result<VerifyReport, CncError> {
        verify_gcode(&VerifyProgram {
            gcode: text,
            stock: &self.stock,
            pocket: &self.region,
            tool_radius: self.params.tool_radius,
            rapid_feed: RAPID_FEED,
            z_max: self.params.top + self.params.clearance,
            tolerance: PROGRAM_TOLERANCE,
            fixtures: &[],
        })
    }

    fn rejects(&self, text: &str) -> bool {
        match self.report(text) {
            Ok(report) => !report.is_clear(),
            Err(_) => true,
        }
    }
}

#[expect(clippy::unwrap_used, reason = "the test names are valid Part ids")]
fn part(name: &str) -> PartId {
    PartId::new(name).unwrap()
}

fn outer_ring(
    count: usize,
    radii: &[f64],
    angle_jitter: &[f64],
    scale: f64,
    turn: f64,
    origin: Point2,
) -> Vec<Point2> {
    let spacing = TAU / count as f64;
    (0..count)
        .map(|i| {
            let angle = turn
                + spacing * i as f64
                + (angle_jitter[i % angle_jitter.len()] - 0.5) * spacing * 0.6;
            let radius = scale * (0.7 + 0.6 * radii[i % radii.len()]);
            Point2::new(
                origin.x + radius * angle.cos(),
                origin.y + radius * angle.sin(),
            )
        })
        .collect()
}

fn hole_ring(count: usize, radius: f64, center: Point2, turn: f64) -> Vec<Point2> {
    let mut ring: Vec<Point2> = (0..count)
        .map(|i| {
            let angle = turn + TAU * i as f64 / count as f64;
            Point2::new(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            )
        })
        .collect();
    if signed_area(&ring) > 0.0 {
        ring.reverse();
    }
    ring
}

fn fixture() -> impl Strategy<Value = Fixture> {
    (
        proptest::collection::vec(0.0f64..1.0, 5..=9),
        proptest::collection::vec(0.0f64..1.0, 5..=9),
        60.0f64..95.0,
        0.0f64..TAU,
        -150.0f64..150.0,
        -150.0f64..150.0,
        3usize..=6,
        5.0f64..14.0,
        -8.0f64..8.0,
        -8.0f64..8.0,
        prop::bool::ANY,
        1usize..=3,
    )
        .prop_filter_map(
            "a hole that fits with room for the tool",
            |(radii, angles, scale, turn, ox, oy, sides, hole_radius, hx, hy, circle, levels)| {
                let mut outer = outer_ring(
                    radii.len(),
                    &radii,
                    &angles,
                    scale,
                    turn,
                    Point2::new(ox, oy),
                );
                if signed_area(&outer) < 0.0 {
                    outer.reverse();
                }
                if is_convex(&outer) || Point2::new(ox, oy).norm() < 20.0 {
                    return None;
                }
                let center = Point2::new(ox + hx + hole_radius * 0.2, oy + hy - hole_radius * 0.15);
                if !point_in_ring(center, &outer) {
                    return None;
                }
                let wall = distance_to_ring(center, &outer);
                if wall <= hole_radius + 2.0 {
                    return None;
                }
                let tool_radius = hole_radius * 0.2;
                if tool_radius < 0.8 {
                    return None;
                }
                let hole = if circle {
                    Hole::Circle(Circle::new(center, hole_radius))
                } else {
                    Hole::Ring(hole_ring(sides, hole_radius, center, turn * 0.5))
                };
                let (min, max) = bounds(&outer);
                let region = Region {
                    outer,
                    holes: vec![hole],
                };
                let stepdown = 1.5 + tool_radius * 0.25;
                let depth = stepdown * levels as f64;
                let margin = 10.0 + tool_radius;
                let stock = Stock {
                    id: part("stock"),
                    footprint: Bounds2::new(
                        Point2::new(min.x.min(0.0) - margin, min.y.min(0.0) - margin),
                        Point2::new(max.x.max(0.0) + margin, max.y.max(0.0) + margin),
                    ),
                    top: 0.0,
                    thickness: depth + 10.0,
                    material: None,
                };
                Some(Fixture {
                    region,
                    stock,
                    params: PocketParams {
                        tool_radius,
                        stepover: tool_radius * 1.5,
                        stepdown,
                        depth,
                        top: 0.0,
                        clearance: 5.0,
                        feed: 600.0,
                        plunge_feed: 200.0,
                        lead_in: tool_radius * 0.5,
                        max_engagement: PI,
                        cleanup_step: None,
                    },
                })
            },
        )
}

fn is_convex(ring: &[Point2]) -> bool {
    let count = ring.len();
    let mut sign: Option<i8> = None;
    for i in 0..count {
        let a = ring[i];
        let b = ring[(i + 1) % count];
        let c = ring[(i + 2) % count];
        let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
        if cross.abs() < 1e-9 {
            continue;
        }
        let turn = if cross > 0.0 { 1 } else { -1 };
        match sign {
            None => sign = Some(turn),
            Some(seen) if seen != turn => return false,
            Some(_) => {}
        }
    }
    true
}

fn bounds(ring: &[Point2]) -> (Point2, Point2) {
    let min = Point2::new(
        ring.iter().map(|p| p.x).fold(f64::INFINITY, f64::min),
        ring.iter().map(|p| p.y).fold(f64::INFINITY, f64::min),
    );
    let max = Point2::new(
        ring.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max),
        ring.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max),
    );
    (min, max)
}

fn clearance_violation(
    region: &Region,
    stock: &Stock,
    path: &Toolpath,
    tool_radius: f64,
) -> Option<String> {
    for mov in path.moves.iter().filter(|mov| mov.kind.is_cut()) {
        let xy = mov.to.xy();
        if !region.contains(xy) {
            return Some(format!("cut outside the pocket at {xy:?}"));
        }
        if region.boundary_distance(xy) < tool_radius - TOLERANCE {
            return Some(format!(
                "cut {:.4} mm from a wall, tool radius {tool_radius} at {xy:?}",
                region.boundary_distance(xy)
            ));
        }
        if !stock.footprint.contains(xy, TOLERANCE) {
            return Some(format!("cut outside the stock at {xy:?}"));
        }
    }
    None
}

fn failed(error: CncError) -> TestCaseError {
    TestCaseError::fail(format!("the kernel refused a valid pocket: {error:?}"))
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 24,
        max_shrink_iters: 512,
        rng_seed: RngSeed::Fixed(SEED),
        ..ProptestConfig::default()
    })]

    #[test]
    fn a_generated_pocket_never_gouges_or_leaves_the_stock(f in fixture()) {
        let (path, text) = f.program().map_err(failed)?;
        prop_assert!(
            path.moves.iter().any(|mov| mov.kind.is_cut()),
            "no cutting move was emitted"
        );
        if let Some(violation) = clearance_violation(&f.region, &f.stock, &path, f.params.tool_radius) {
            prop_assert!(false, "{violation}");
        }
        let report = f.report(&text).map_err(failed)?;
        prop_assert!(report.gouges.is_empty(), "gouges: {:?}", report.gouges);
        prop_assert!(
            report.stock_violations.is_empty(),
            "stock: {:?}",
            report.stock_violations
        );
        for level in &report.levels {
            prop_assert!(level.is_clear(), "level {}: {level:?}", level.z);
        }
    }

    #[test]
    fn the_verifier_accepts_the_post_and_refuses_one_bad_coordinate(f in fixture()) {
        let (path, text) = f.program().map_err(failed)?;
        prop_assert!(f.report(&text).map_err(failed)?.is_clear());

        let mut below = path.clone();
        let rapid = below.moves.iter_mut().find(|mov| mov.kind.is_rapid() && mov.to.z > f.params.top);
        if let Some(rapid) = rapid {
            rapid.to = Point3::new(rapid.to.x, rapid.to.y, f.params.top - 1.0);
            let bad = f.post(&below).map_err(failed)?;
            prop_assert!(f.rejects(&bad), "a rapid below the top was accepted");
        }

        let mut walled = path.clone();
        if let Some(index) = walled.moves.iter().position(|mov| mov.kind.is_cut()) {
            let wall = walled.moves[index];
            let target = Point2::new(
                f.region.outer[0].x + (f.region.outer[1].x - f.region.outer[0].x) * 0.5,
                f.region.outer[0].y + (f.region.outer[1].y - f.region.outer[0].y) * 0.5,
            );
            walled.moves[index].to = Point3::new(target.x, target.y, wall.to.z);
            walled.moves[index].arc = None;
            let bad = f.post(&walled).map_err(failed)?;
            prop_assert!(f.rejects(&bad), "a cut at the wall was accepted");
        }

        let mut mismatched = path;
        if let Some(arc) = mismatched.moves.iter_mut().find_map(|mov| mov.arc.as_mut()) {
            arc.i += 0.5;
            let bad = f.post(&mismatched).map_err(failed)?;
            prop_assert!(f.rejects(&bad), "an arc radius mismatch was accepted");
        }
    }

    #[test]
    fn two_generations_are_bit_identical(f in fixture()) {
        let first = f.program().map_err(failed)?;
        let second = f.program().map_err(failed)?;
        prop_assert_eq!(&first.1, &second.1);
        prop_assert_eq!(first.0.moves.len(), second.0.moves.len());
        for (a, b) in first.0.moves.iter().zip(&second.0.moves) {
            prop_assert_eq!(a.kind, b.kind);
            prop_assert_eq!(a.to.x.to_bits(), b.to.x.to_bits());
            prop_assert_eq!(a.to.y.to_bits(), b.to.y.to_bits());
            prop_assert_eq!(a.to.z.to_bits(), b.to.z.to_bits());
        }
        let one = f.report(&first.1).map_err(failed)?;
        let two = f.report(&second.1).map_err(failed)?;
        prop_assert_eq!(one.cycle_time.to_bits(), two.cycle_time.to_bits());
    }
}

#[test]
fn the_clearance_property_catches_a_half_radius_kernel() {
    let region = Region {
        outer: vec![
            Point2::new(-50.0, -40.0),
            Point2::new(50.0, -40.0),
            Point2::new(50.0, 40.0),
            Point2::new(-50.0, 40.0),
        ],
        holes: vec![Hole::Circle(Circle::new(Point2::new(0.0, 0.0), 10.0))],
    };
    let stock = Stock {
        id: part("stock"),
        footprint: Bounds2::new(Point2::new(-60.0, -60.0), Point2::new(60.0, 60.0)),
        top: 0.0,
        thickness: 20.0,
        material: None,
    };
    let params = PocketParams {
        tool_radius: 4.0,
        stepover: 2.0,
        stepdown: 2.0,
        depth: 4.0,
        top: 0.0,
        clearance: 5.0,
        feed: 600.0,
        plunge_feed: 200.0,
        lead_in: 1.0,
        max_engagement: PI,
        cleanup_step: None,
    };
    let half = PocketParams {
        tool_radius: 2.0,
        ..params
    };
    let wrong = pocket_toolpath(&region, &half, part("path"), part("pocket"))
        .unwrap_or_else(|error| panic!("the half-radius kernel refused: {error:?}"));
    assert!(
        clearance_violation(&region, &stock, &wrong, params.tool_radius).is_some(),
        "the half-radius path passed the clearance property"
    );
    let right = pocket_toolpath(&region, &params, part("path"), part("pocket"))
        .unwrap_or_else(|error| panic!("the kernel refused: {error:?}"));
    assert_eq!(
        clearance_violation(&region, &stock, &right, params.tool_radius),
        None
    );
}

fn ref_cross(a: Point2, b: Point2) -> f64 {
    a.x * b.y - a.y * b.x
}

fn ref_segments_cross(a: Point2, b: Point2, c: Point2, d: Point2) -> bool {
    let ab = b.minus(a);
    let cd = d.minus(c);
    let d1 = ref_cross(ab, c.minus(a));
    let d2 = ref_cross(ab, d.minus(a));
    let d3 = ref_cross(cd, a.minus(c));
    let d4 = ref_cross(cd, b.minus(c));
    let sab = (d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0);
    let scd = (d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0);
    sab && scd
}

fn ref_ring_self_intersects(ring: &[Point2]) -> bool {
    let n = ring.len();
    if n < 4 {
        return false;
    }
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        for j in (i + 1)..n {
            if (i + 1) % n == j || (j + 1) % n == i {
                continue;
            }
            if ref_segments_cross(a, b, ring[j], ring[(j + 1) % n]) {
                return true;
            }
        }
    }
    false
}

fn ref_rings_cross(first: &[Point2], second: &[Point2]) -> bool {
    if first.len() < 2 || second.len() < 2 {
        return false;
    }
    for i in 0..first.len() {
        let a = first[i];
        let b = first[(i + 1) % first.len()];
        for j in 0..second.len() {
            if ref_segments_cross(a, b, second[j], second[(j + 1) % second.len()]) {
                return true;
            }
        }
    }
    false
}

fn next_u64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    x.wrapping_mul(2685821657736338717)
}

fn rand_f64(state: &mut u64, lo: f64, hi: f64) -> f64 {
    let u = (next_u64(state) >> 11) as f64 * (1.0 / 9007199254740992.0);
    lo + (hi - lo) * u
}

#[test]
fn bvh_ring_predicates_match_bruteforce_over_500_cases() {
    let mut rng = 0x51A7_CAFE_BEEF_1234_u64;
    for case in 0..550usize {
        let n = 17 + (case % 48);
        let star = case % 2 == 0;
        let ring: Vec<Point2> = (0..n)
            .map(|i| {
                let ang = TAU * i as f64 / n as f64 + rand_f64(&mut rng, -0.05, 0.05);
                let r = if star {
                    rand_f64(&mut rng, 4.0, 20.0)
                } else {
                    15.0 + rand_f64(&mut rng, -1.0, 1.0)
                };
                Point2::new(r * ang.cos(), r * ang.sin())
            })
            .collect();
        assert_eq!(
            arc_cam::cnc::geom::ring_self_intersects(&ring),
            ref_ring_self_intersects(&ring),
            "self-intersect mismatch case {case}"
        );
        let m = 17 + ((case * 7) % 41);
        let shift = if case % 3 == 0 {
            0.0
        } else {
            rand_f64(&mut rng, -35.0, 35.0)
        };
        let other: Vec<Point2> = (0..m)
            .map(|i| {
                let ang = TAU * i as f64 / m as f64;
                let r = rand_f64(&mut rng, 6.0, 18.0);
                Point2::new(shift + r * ang.cos(), r * ang.sin())
            })
            .collect();
        assert_eq!(
            arc_cam::cnc::geom::rings_cross(&ring, &other),
            ref_rings_cross(&ring, &other),
            "rings_cross mismatch case {case}"
        );
    }
}
