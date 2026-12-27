use arc_solid::{Outline, Vertex};

use super::{Corner, bevels, drafts, lengths, rounds};

fn filleted_outline(points: &[(Corner, f64)]) -> Outline {
    let count = points.len();
    let mut vertices = Vec::new();
    for (index, &((x, y), radius)) in points.iter().enumerate() {
        if radius <= 0.0 {
            vertices.push(Vertex { x, y, bulge: 0.0 });
            continue;
        }
        let (before, _) = points[(index + count - 1) % count];
        let (after, _) = points[(index + 1) % count];
        let (ax, ay) = (before.0 - x, before.1 - y);
        let (bx, by) = (after.0 - x, after.1 - y);
        let (al, bl) = (ax.hypot(ay), bx.hypot(by));
        let turn = ax.mul_add(by, -(ay * bx)).atan2(ax.mul_add(bx, ay * by));
        let reach = radius / (turn.abs() / 2.0).tan();
        let sweep = (std::f64::consts::PI - turn.abs()) / 4.0;
        let bulge = if turn > 0.0 {
            -sweep.tan()
        } else {
            sweep.tan()
        };
        vertices.push(Vertex {
            x: x + ax * (reach / al),
            y: y + ay * (reach / al),
            bulge,
        });
        vertices.push(Vertex {
            x: x + bx * (reach / bl),
            y: y + by * (reach / bl),
            bulge: 0.0,
        });
    }
    Outline { vertices }
}

const ROD: [(f64, f64); 10] = [
    (0.0, 0.0),
    (0.0, 18.0),
    (2.0, 20.0),
    (40.0, 20.0),
    (40.0, 18.5),
    (43.0, 18.5),
    (43.0, 25.0),
    (90.0, 25.0),
    (90.0, 15.0),
    (120.0, 15.0),
];

#[test]
fn every_step_has_its_own_length_and_diameter() {
    let mut rod = ROD.to_vec();
    rod.push((120.0, 0.0));
    assert_eq!(bevels(&rod), [(2.0, (1.0, 19.0))]);
    assert_eq!(
        lengths(&rod),
        [(0.0, 40.0), (0.0, 43.0), (0.0, 90.0), (0.0, 120.0)]
    );
    rod.insert(10, (120.0, 10.0));
    rod.insert(11, (150.0, 10.0));
    rod[12] = (150.0, 0.0);
    let steps = [
        (0.0, 40.0),
        (40.0, 43.0),
        (43.0, 90.0),
        (90.0, 120.0),
        (120.0, 150.0),
        (0.0, 150.0),
    ];
    assert_eq!(lengths(&rod), steps);
    let rod_outline = Outline::polygon(&rod);
    let found: Vec<f64> = rounds(&rod, &rod_outline)
        .iter()
        .map(|round| round.1)
        .collect();
    assert_eq!(found, [20.0, 18.5, 25.0, 15.0, 10.0]);
    assert_eq!(rounds(&rod, &rod_outline)[2].0, (43.0, 90.0));
}

#[test]
fn a_bore_is_known_from_the_outside() {
    let ring = [(0.0, 10.0), (30.0, 10.0), (30.0, 20.0), (0.0, 20.0)];
    let outline = Outline::polygon(&ring);
    let found: Vec<(f64, bool)> = rounds(&ring, &outline).iter().map(|r| (r.1, r.2)).collect();
    assert_eq!(found, [(10.0, true), (20.0, false)]);
}

#[test]
fn cast_draft_keeps_end_face_nominals_and_steep_cone() {
    let drop = 20.0 * 7.0_f64.to_radians().tan();
    let blank = [
        (0.0, 50.0),
        (130.0, 50.0),
        (130.0, 85.0),
        (110.0, 85.0 + drop),
        (110.0, 207.5 - drop),
        (130.0, 207.5),
        (130.0, 250.0),
        (0.0, 250.0),
        (0.0, 207.5),
        (20.0, 207.5 - drop),
        (20.0, 85.0 + drop),
        (0.0, 85.0),
    ];
    let found: Vec<f64> = rounds(&blank, &Outline::polygon(&blank))
        .iter()
        .map(|r| r.1)
        .collect();
    assert!(found.contains(&50.0));
    assert!(found.contains(&250.0));
    assert!(found.contains(&85.0));
    assert!(found.contains(&207.5));
    assert!(!found.iter().any(|r| (r - (85.0 + drop)).abs() < 1e-3));
    assert!(!found.iter().any(|r| (r - (207.5 - drop)).abs() < 1e-3));
    assert_eq!(lengths(&blank), [(0.0, 20.0), (110.0, 130.0), (0.0, 130.0)]);
    let found_drafts = drafts(&blank);
    assert_eq!(found_drafts.len(), 1);
    assert!((found_drafts[0].0 - 7.0).abs() < 1e-6);

    let cone = [
        (0.0, 20.0),
        (20.0, 30.0),
        (40.0, 30.0),
        (40.0, 0.0),
        (0.0, 0.0),
    ];
    let found: Vec<f64> = rounds(&cone, &Outline::polygon(&cone))
        .iter()
        .map(|r| r.1)
        .collect();
    assert!(found.contains(&20.0));
    assert!(found.contains(&30.0));
}

#[test]
fn cast_draft_drops_interior_fractional_fillet_endpoint() {
    let drop = 20.0 * 7.0_f64.to_radians().tan();
    let mid = 85.0 + drop + 2.0;
    let blank = [
        (0.0, 50.0),
        (130.0, 50.0),
        (130.0, 85.0),
        (110.0, 85.0 + drop),
        (90.0, mid),
        (90.0, 200.0),
        (40.0, 200.0),
        (40.0, mid),
        (20.0, 85.0 + drop),
        (0.0, 85.0),
    ];
    let found: Vec<f64> = rounds(&blank, &Outline::polygon(&blank))
        .iter()
        .map(|r| r.1)
        .collect();
    assert!(found.contains(&85.0));
    assert!(!found.iter().any(|r| (r - (85.0 + drop)).abs() < 1e-3));
    assert!(!found.iter().any(|r| (r - mid).abs() < 1e-3));
}

#[test]
fn symmetric_recess_chains_local_depths() {
    let right_rim = [
        (0.0, 40.0),
        (196.0, 40.0),
        (196.0, 70.0),
        (176.0, 70.0),
        (176.0, 180.0),
        (196.0, 180.0),
        (196.0, 220.0),
        (96.0, 220.0),
        (96.0, 180.0),
        (116.0, 180.0),
        (116.0, 70.0),
        (96.0, 70.0),
        (0.0, 70.0),
    ];
    assert_eq!(
        lengths(&right_rim),
        [(96.0, 116.0), (176.0, 196.0), (96.0, 196.0), (0.0, 196.0)]
    );

    let left_rim = [
        (0.0, 40.0),
        (196.0, 40.0),
        (196.0, 70.0),
        (100.0, 70.0),
        (80.0, 70.0),
        (80.0, 180.0),
        (100.0, 180.0),
        (100.0, 220.0),
        (0.0, 220.0),
        (0.0, 180.0),
        (20.0, 180.0),
        (20.0, 70.0),
        (0.0, 70.0),
    ];
    assert_eq!(
        lengths(&left_rim),
        [(0.0, 20.0), (80.0, 100.0), (0.0, 100.0), (0.0, 196.0)]
    );

    let grooved = [
        (0.0, 0.0),
        (196.0, 0.0),
        (196.0, 180.0),
        (176.0, 180.0),
        (176.0, 140.0),
        (116.0, 140.0),
        (116.0, 180.0),
        (96.0, 180.0),
        (96.0, 80.0),
        (0.0, 80.0),
    ];
    assert_eq!(
        lengths(&grooved),
        [(96.0, 116.0), (176.0, 196.0), (96.0, 196.0), (0.0, 196.0)]
    );

    let monotone = [
        (0.0, 0.0),
        (130.0, 0.0),
        (130.0, 30.0),
        (110.0, 30.0),
        (110.0, 25.0),
        (20.0, 25.0),
        (20.0, 20.0),
        (0.0, 20.0),
    ];
    assert_eq!(
        lengths(&monotone),
        [(0.0, 20.0), (0.0, 110.0), (0.0, 130.0)]
    );
}

#[test]
fn drafts_picks_longest_flank_oriented_from_outer_face() {
    let tan7 = 7.0_f64.to_radians().tan();
    let d_short = 20.0 * tan7;
    let d_long = 116.0 * tan7;
    let profile = [
        (0.0, 40.0),
        (196.0, 40.0),
        (196.0, 70.0),
        (176.0, 70.0 + d_short),
        (176.0, 190.0 - d_short),
        (196.0, 190.0),
        (196.0, 210.0),
        (96.0, 210.0),
        (96.0, 190.0),
        (116.0, 190.0 - d_short),
        (116.0, 70.0 + d_long),
        (0.0, 70.0),
    ];
    let found = drafts(&profile);
    assert_eq!(found.len(), 1);
    let (deg, a, b) = found[0];
    assert!((deg - 7.0).abs() < 1e-6);
    assert!((a.0 - 0.0).abs() < 1e-6);
    assert!((a.1 - 70.0).abs() < 1e-6);
    assert!((b.0 - 116.0).abs() < 1e-6);
}

#[test]
fn rounds_keeps_tapered_end_face_nominal_and_skips_interior_fractions() {
    let drop = 20.0 * 7.0_f64.to_radians().tan();
    let r_end = 190.0 - drop;
    let r_inner = 85.0 + drop;
    let profile = [
        (0.0, 40.0),
        (100.0, 40.0),
        (100.0, r_end),
        (80.0, 190.0),
        (80.0, 210.0),
        (20.0, 210.0),
        (20.0, r_inner),
        (0.0, 85.0),
    ];
    let found: Vec<f64> = rounds(&profile, &Outline::polygon(&profile))
        .iter()
        .map(|r| r.1)
        .collect();
    assert!(found.iter().any(|r| (*r - r_end).abs() < 1e-6));
    assert!(found.iter().any(|r| (*r - 85.0).abs() < 1e-6));
    assert!(!found.iter().any(|r| (*r - r_inner).abs() < 1e-3));
}

#[test]
fn filleted_tapered_end_faces_emit_nominal_and_skip_sharp_fractions() {
    let draft = 7.0_f64.to_radians();
    let (tan7, sin7, cos7) = (draft.tan(), draft.sin(), draft.cos());
    let (fillet_r, end_fillet_r) = (8.0, 4.0);
    let r_hub_web = 90.0 + fillet_r * (1.0 - cos7) + fillet_r * (1.0 - sin7) * tan7;
    let r_hub_l = r_hub_web - 116.0 * tan7;
    let r_hub_r = r_hub_web - 20.0 * tan7;
    let r_rim_out = 207.5;
    let r_rim_web = r_rim_out - 20.0 * tan7;
    let r_root = 233.26;
    let raw = [
        ((0.0, 0.0), 0.0),
        ((196.0, 0.0), 0.0),
        ((196.0, r_hub_r), end_fillet_r),
        ((176.0, r_hub_web), fillet_r),
        ((176.0, r_rim_web), fillet_r),
        ((196.0, r_rim_out), 0.0),
        ((196.0, r_root), 0.0),
        ((96.0, r_root), 0.0),
        ((96.0, r_rim_out), 0.0),
        ((116.0, r_rim_web), fillet_r),
        ((116.0, r_hub_web), fillet_r),
        ((0.0, r_hub_l), end_fillet_r),
    ];
    let corners: Vec<Corner> = raw.iter().map(|&(c, _)| c).collect();
    let outline = filleted_outline(&raw);
    let found = rounds(&corners, &outline);
    let radii: Vec<f64> = found.iter().map(|r| r.1).collect();
    assert!(
        !radii.iter().any(|r| (*r - r_hub_l).abs() < 1e-3),
        "{radii:?}"
    );
    assert!(
        !radii.iter().any(|r| (*r - r_hub_r).abs() < 1e-3),
        "{radii:?}"
    );
    assert!(
        !radii.iter().any(|r| (*r - r_hub_web).abs() < 1e-3),
        "{radii:?}"
    );
    assert!(
        !radii.iter().any(|r| (*r - r_rim_web).abs() < 1e-3),
        "{radii:?}"
    );
    assert!(
        !radii.iter().any(|r| (*r - 73.140_288).abs() < 0.05),
        "{radii:?}"
    );
    let hub = found
        .iter()
        .find(|r| (r.1 - 85.0).abs() < 1e-6)
        .expect("expected nominal Ø170 hub diameter");
    assert!((hub.0.0 - 195.99).abs() < 1e-3 && (hub.0.1 - 196.01).abs() < 1e-3);
    assert!(
        radii.iter().any(|r| (*r - r_rim_out).abs() < 1e-6),
        "{radii:?}"
    );
}

#[test]
fn filleted_tapered_end_face_keeps_exact_post_fillet_radius() {
    let draft = 7.0_f64.to_radians();
    let end_fillet_r = 4.0;
    let trim = end_fillet_r / ((std::f64::consts::FRAC_PI_2 + draft) / 2.0).tan();
    let r_sharp = 85.0 + trim;
    let r_web = r_sharp + 20.0 * draft.tan();
    let raw = [
        ((0.0, 0.0), 0.0),
        ((100.0, 0.0), 0.0),
        ((100.0, r_sharp), end_fillet_r),
        ((80.0, r_web), 0.0),
        ((80.0, 120.0), 0.0),
        ((0.0, 120.0), 0.0),
    ];
    let corners: Vec<Corner> = raw.iter().map(|&(c, _)| c).collect();
    let outline = filleted_outline(&raw);
    let radii: Vec<f64> = rounds(&corners, &outline).iter().map(|r| r.1).collect();
    assert!(radii.iter().any(|r| (*r - 85.0).abs() < 1e-6), "{radii:?}");
    assert!(
        !radii.iter().any(|r| (*r - r_sharp).abs() < 1e-3),
        "{radii:?}"
    );
}

#[test]
fn a_bore_chamfer_does_not_move_the_face_a_web_is_measured_from() {
    let wheel = [
        (0.0, 67.0),
        (2.0, 65.0),
        (132.0, 65.0),
        (134.0, 67.0),
        (134.0, 104.0),
        (87.0, 110.0),
        (87.0, 280.0),
        (134.0, 286.0),
        (134.0, 310.0),
        (0.0, 310.0),
        (0.0, 286.0),
        (47.0, 280.0),
        (47.0, 110.0),
        (0.0, 104.0),
    ];
    assert_eq!(lengths(&wheel), [(0.0, 47.0), (87.0, 134.0), (0.0, 134.0)]);
}
