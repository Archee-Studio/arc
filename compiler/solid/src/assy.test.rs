use super::{
    AccessIssue, AssyPart, BearingAccess, DisassemblyIssue, FastenerAccess, KinematicIssue,
    MAX_KINEMATIC_SAMPLES, Motion, MountedPart, Obb, Obstacle, RemoveDir, ShaftJournal,
    ShaftStepIssue, SlideEnd, SweptPart, prove_disassembly, prove_journal_monotonicity,
    prove_kinematic_sweep, prove_tool_access,
};
use crate::vector::{Box3, V3};

fn box3(lx: f64, ly: f64, lz: f64, hx: f64, hy: f64, hz: f64) -> Box3 {
    Box3 {
        low: V3::new(lx, ly, lz),
        high: V3::new(hx, hy, hz),
    }
}

#[test]
fn kinematic_sweep_passes_clear_rotation_and_translation() {
    let arm = SweptPart::new(
        "arm",
        box3(10.0, -5.0, -5.0, 50.0, 5.0, 5.0),
        Motion::full_rotation(V3::default(), V3::Z),
    )
    .with_clearance(2.0);
    let slider = SweptPart::new(
        "slider",
        box3(-10.0, -10.0, 30.0, 10.0, 10.0, 40.0),
        Motion::slide(V3::Z, 0.0, 20.0),
    );
    let pillar = Obstacle::new("pillar", box3(60.0, -10.0, -20.0, 80.0, 10.0, 60.0));
    let report = prove_kinematic_sweep(&[arm, slider], &[pillar], 72);
    assert!(report.passed, "{:?}", report.issues);
    assert_eq!(report.sample_count, 72);
    assert!(report.collisions.is_empty());
    assert!(report.worst_hit.is_none());
}

#[test]
fn kinematic_sweep_catches_rotating_collision_and_caps_samples() {
    let arm = SweptPart::new(
        "arm",
        box3(10.0, -4.0, -4.0, 50.0, 4.0, 4.0),
        Motion::full_rotation(V3::default(), V3::Z),
    );
    let post = Obstacle::new("post", box3(-4.0, 40.0, -10.0, 4.0, 60.0, 10.0));
    let report = prove_kinematic_sweep(&[arm], &[post], 999);
    assert!(!report.passed);
    assert_eq!(report.sample_count, MAX_KINEMATIC_SAMPLES);
    assert!(report.issues.contains(&KinematicIssue::StaticCollision));
    let Some(hit) = report.worst_hit else {
        assert!(report.worst_hit.is_some());
        return;
    };
    assert_eq!(hit.part, "arm");
    assert_eq!(hit.obstacle, "post");
    assert!(!hit.moving_pair);
    assert!(
        (hit.sample_value - 90.0).abs() <= 2.0,
        "deg={}",
        hit.sample_value
    );
    assert!(hit.penetration_mm > 7.9, "pen={}", hit.penetration_mm);
}

#[test]
fn kinematic_sweep_catches_moving_part_pair_collision() {
    let a = SweptPart::new(
        "carriage_a",
        box3(-5.0, -5.0, -5.0, 5.0, 5.0, 5.0),
        Motion::slide(V3::X, 0.0, 20.0),
    );
    let b = SweptPart::new(
        "carriage_b",
        box3(25.0, -5.0, -5.0, 35.0, 5.0, 5.0),
        Motion::slide(V3::new(-1.0, 0.0, 0.0), 0.0, 20.0),
    );
    let report = prove_kinematic_sweep(&[a, b], &[], 21);
    assert!(!report.passed);
    assert!(report.issues.contains(&KinematicIssue::MovingCollision));
    let Some(hit) = report.worst_hit else {
        assert!(report.worst_hit.is_some());
        return;
    };
    assert!(hit.moving_pair);
    assert!(hit.penetration_mm > 9.5);
}

#[test]
fn kinematic_sweep_catches_translation_stroke_and_invalid_inputs() {
    let bad = SweptPart::new(
        "bad",
        box3(0.0, 0.0, 0.0, 10.0, 10.0, 10.0),
        Motion::slide(V3::default(), 5.0, 1.0),
    );
    let report = prove_kinematic_sweep(&[bad], &[], 10);
    assert!(!report.passed);
    assert!(report.issues.contains(&KinematicIssue::InvalidAxis));
    assert!(report.issues.contains(&KinematicIssue::InvalidTravel));

    let slider = SweptPart::new(
        "ram",
        box3(0.0, 0.0, 0.0, 10.0, 10.0, 10.0),
        Motion::slide(V3::X, 0.0, 30.0),
    );
    let stop = Obstacle::new("stop", box3(25.0, -2.0, -2.0, 35.0, 12.0, 12.0));
    let hit_report = prove_kinematic_sweep(&[slider], &[stop], 31);
    assert!(!hit_report.passed);
    let Some(hit) = hit_report.worst_hit else {
        assert!(hit_report.worst_hit.is_some());
        return;
    };
    assert!(
        (hit.sample_value - 25.0).abs() <= 1.0,
        "stroke={}",
        hit.sample_value
    );
    assert!(
        (hit.penetration_mm - 10.0).abs() <= 1.0,
        "pen={}",
        hit.penetration_mm
    );
}

#[test]
fn disassembly_proves_topological_peel_order() {
    let base = AssyPart::fixed("base", box3(0.0, 0.0, 0.0, 40.0, 40.0, 10.0));
    let core = AssyPart::removable(
        "core",
        box3(5.0, 5.0, 10.0, 35.0, 35.0, 20.0),
        [RemoveDir::PosZ],
    );
    let lid = AssyPart::removable(
        "lid",
        box3(0.0, 0.0, 20.0, 40.0, 40.0, 25.0),
        [RemoveDir::PosZ],
    );
    let report = prove_disassembly(&[base, core, lid]);
    assert!(report.passed, "{:?}", report.issues);
    assert_eq!(report.fixed_count, 1);
    assert_eq!(report.removable_count, 2);
    assert!(report.trapped.is_empty());
    let order: Vec<&str> = report.steps.iter().map(|s| s.part.as_str()).collect();
    assert_eq!(order, vec!["lid", "core"]);
}

#[test]
fn disassembly_detects_deadlocked_and_trapped_parts() {
    let wall_lo = AssyPart::fixed("wall_lo", box3(-10.0, 0.0, 0.0, 0.0, 20.0, 20.0));
    let wall_hi = AssyPart::fixed("wall_hi", box3(20.0, 0.0, 0.0, 30.0, 20.0, 20.0));
    let a = AssyPart::removable(
        "a",
        box3(0.0, 0.0, 0.0, 10.0, 20.0, 20.0),
        [RemoveDir::NegX, RemoveDir::PosX],
    );
    let b = AssyPart::removable(
        "b",
        box3(10.0, 0.0, 0.0, 20.0, 20.0, 20.0),
        [RemoveDir::NegX, RemoveDir::PosX],
    );
    let report = prove_disassembly(&[wall_lo, wall_hi, a, b]);
    assert!(!report.passed);
    assert!(report.issues.contains(&DisassemblyIssue::TrappedPart));
    assert!(report.issues.contains(&DisassemblyIssue::Deadlock));
    assert_eq!(report.trapped, vec!["a", "b"]);
}

#[test]
fn disassembly_detects_single_trapped_part_between_fixed_flanges() {
    let left = AssyPart::fixed("left", box3(0.0, 0.0, 0.0, 10.0, 20.0, 20.0));
    let right = AssyPart::fixed("right", box3(20.0, 0.0, 0.0, 30.0, 20.0, 20.0));
    let pin = AssyPart::removable(
        "pin",
        box3(10.0, 5.0, 5.0, 20.0, 15.0, 15.0),
        [RemoveDir::NegX, RemoveDir::PosX],
    );
    let report = prove_disassembly(&[left, right, pin]);
    assert!(!report.passed);
    assert_eq!(report.trapped, vec!["pin"]);
    assert!(report.issues.contains(&DisassemblyIssue::TrappedPart));
    assert!(!report.issues.contains(&DisassemblyIssue::Deadlock));
}

#[test]
fn tool_access_passes_clear_fasteners_and_puller_bearings() {
    let bolt = FastenerAccess::new("m10_cap", V3::new(0.0, 0.0, 20.0), V3::Z, 10.0, 30.0);
    let far_wall = Obstacle::new("wall", box3(20.0, -20.0, 0.0, 30.0, 20.0, 60.0));
    let bearing_ok = BearingAccess::new("brg_a", 12.0, 8.0).with_outer_ring(10.0, 7.0);
    let bearing_slot = BearingAccess::new("brg_b", 12.0, 14.0).with_puller_slot();
    let report = prove_tool_access(&[bolt], &[bearing_ok, bearing_slot], &[far_wall]);
    assert!(report.passed, "{:?}", report.findings);
    assert_eq!(report.fasteners_checked, 1);
    assert_eq!(report.bearings_checked, 2);
}

#[test]
fn tool_access_catches_radial_withdrawal_and_puller_blocks() {
    let radial_bolt = FastenerAccess::new("m10_rad", V3::new(0.0, 0.0, 10.0), V3::Z, 10.0, 25.0);
    let axial_bolt = FastenerAccess::new("m10_ax", V3::new(50.0, 0.0, 10.0), V3::Z, 10.0, 30.0);
    let close_rib = Obstacle::new("rib", box3(10.0, -5.0, 0.0, 20.0, 5.0, 20.0));
    let low_roof = Obstacle::new("roof", box3(40.0, -10.0, 25.0, 60.0, 10.0, 35.0));
    let bad_bearing = BearingAccess::new("brg_bad", 10.0, 11.0).with_outer_ring(9.0, 9.5);
    let jaw_bearing = BearingAccess::new("brg_jaw", 10.0, 6.0).with_jaw_corridor(
        V3::new(100.0, 0.0, 0.0),
        V3::X,
        8.0,
        15.0,
    );
    let housing = Obstacle::new("housing", box3(88.0, -4.0, -4.0, 95.0, 4.0, 4.0));

    let report = prove_tool_access(
        &[radial_bolt, axial_bolt],
        &[bad_bearing, jaw_bearing],
        &[close_rib, low_roof, housing],
    );
    assert!(!report.passed);
    assert!(report.issues.contains(&AccessIssue::WrenchRadialBlocked));
    assert!(
        report
            .issues
            .contains(&AccessIssue::WrenchWithdrawalBlocked)
    );
    assert!(
        report
            .issues
            .contains(&AccessIssue::BearingInnerGripBlocked)
    );
    assert!(
        report
            .issues
            .contains(&AccessIssue::BearingOuterGripBlocked)
    );
    assert!(report.issues.contains(&AccessIssue::BearingJawBlocked));
}

#[test]
fn shaft_monotonicity_passes_stepped_shaft_from_valid_ends() {
    let steps = vec![
        ShaftJournal::new("j_gear", 30.0, 70.0, 50.0),
        ShaftJournal::new("j_left", 0.0, 30.0, 40.0).precision_seat(),
        ShaftJournal::new("j_right", 70.0, 100.0, 35.0).precision_seat(),
    ];
    let mounts = vec![
        MountedPart::new("gear", "j_gear", 50.0).interference_fit(),
        MountedPart::new("brg_l", "j_left", 40.0).interference_fit(),
        MountedPart::new("brg_r", "j_right", 35.0).interference_fit(),
    ];
    let report = prove_journal_monotonicity(&steps, &mounts);
    assert!(report.passed, "{:?}", report.findings);
    let ends: Vec<SlideEnd> = report.plans.iter().map(|p| p.end).collect();
    assert_eq!(ends, vec![SlideEnd::Left, SlideEnd::Left, SlideEnd::Right]);
}

#[test]
fn shaft_monotonicity_catches_trapped_middle_step_and_precision_scoring() {
    let trapped_steps = vec![
        ShaftJournal::new("left_big", 0.0, 20.0, 50.0),
        ShaftJournal::new("mid_small", 20.0, 50.0, 40.0),
        ShaftJournal::new("right_big", 50.0, 70.0, 45.0),
    ];
    let trapped_mounts = vec![MountedPart::new("brg", "mid_small", 40.0)];
    let trapped = prove_journal_monotonicity(&trapped_steps, &trapped_mounts);
    assert!(!trapped.passed);
    assert!(
        trapped
            .issues
            .contains(&ShaftStepIssue::StepBlockedBothEnds)
    );
    assert_eq!(trapped.findings.len(), 2);

    let score_steps = vec![
        ShaftJournal::new("seat_a", 0.0, 25.0, 40.0).precision_seat(),
        ShaftJournal::new("shoulder", 25.0, 55.0, 45.0),
        ShaftJournal::new("seat_b", 55.0, 80.0, 40.0).precision_seat(),
    ];
    let score_mounts = vec![
        MountedPart::new("sleeve", "seat_b", 40.0).interference_fit(),
        MountedPart::new("seal", "seat_a", 40.0),
    ];
    let clean_right = prove_journal_monotonicity(&score_steps, &score_mounts);
    assert!(clean_right.passed, "{:?}", clean_right.findings);
    assert_eq!(
        clean_right.plans.first().map(|p| p.end),
        Some(SlideEnd::Right)
    );

    let forced_score_steps = vec![
        ShaftJournal::new("seat_outer", 0.0, 25.0, 40.0).precision_seat(),
        ShaftJournal::new("seat_inner", 25.0, 50.0, 40.0).precision_seat(),
        ShaftJournal::new("big_flange", 50.0, 70.0, 60.0),
    ];
    let forced_mounts = vec![MountedPart::new("inner_brg", "seat_inner", 40.0).interference_fit()];
    let scored = prove_journal_monotonicity(&forced_score_steps, &forced_mounts);
    assert!(!scored.passed);
    assert!(
        scored
            .issues
            .contains(&ShaftStepIssue::PrecisionSeatScoring)
    );
    assert_eq!(
        scored
            .findings
            .first()
            .and_then(|f| f.blocking_journal.as_deref()),
        Some("seat_outer")
    );
}

#[test]
fn kinematic_multi_turn_sweep_includes_end_angle() {
    let moving = SweptPart::new(
        "arm",
        box3(10.0, -1.0, -1.0, 20.0, 1.0, 1.0),
        Motion::arc(V3::new(0.0, 0.0, 0.0), V3::Z, 0.0, 450.0),
    );
    let obstacle = Obstacle::new("stop", box3(-0.5, 12.0, -0.5, 0.5, 18.0, 0.5));
    let report = prove_kinematic_sweep(&[moving], &[obstacle], 4);
    assert!(
        report
            .collisions
            .iter()
            .any(|c| (c.sample_value - 450.0).abs() < 1e-6),
        "{:?}",
        report.collisions
    );
}

#[test]
fn kinematic_sweep_sap_matches_bruteforce_variable_sizes() {
    let mut seed = 0xDEAD_BEEF_CAFE_BABEu64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        f64::from(u32::try_from(seed % 1000).unwrap_or(0)) / 20.0 - 25.0
    };
    let moving: Vec<SweptPart> = (0..18_usize)
        .map(|i| {
            let x = next();
            let y = next();
            let z = next();
            let wx = 2.0 + super::usize_to_f64(i % 7) * 1.5;
            let wy = 2.0 + super::usize_to_f64(i % 5);
            let wz = 2.0 + super::usize_to_f64(i % 3);
            let motion = if i % 2 == 0 {
                Motion::arc(V3::new(0.0, 0.0, 0.0), V3::Z, 0.0, 180.0)
            } else {
                Motion::slide(V3::new(1.0, 0.2, 0.0), -10.0, 10.0)
            };
            SweptPart::new(
                format!("m{i}"),
                box3(x, y, z, x + wx, y + wy, z + wz),
                motion,
            )
            .with_clearance(super::usize_to_f64(i % 4) * 0.5)
        })
        .collect();
    let obstacles: Vec<Obstacle> = (0..32_usize)
        .map(|i| {
            let x = next();
            let y = next();
            let z = next();
            let wx = 1.0 + super::usize_to_f64(i % 9) * 2.0;
            Obstacle::new(format!("o{i}"), box3(x, y, z, x + wx, y + 4.0, z + 4.0))
        })
        .collect();

    let report = prove_kinematic_sweep(&moving, &obstacles, 12);
    let mut ref_hits = std::collections::BTreeMap::<(usize, usize, bool), f64>::new();
    let mut poses = Vec::with_capacity(moving.len());
    for s in 0..12_usize {
        poses.clear();
        for p in &moving {
            let t = super::usize_to_f64(s) / 11.0;
            let obb = match p.motion {
                Motion::Rotate {
                    pivot,
                    axis,
                    start_deg,
                    end_deg,
                } => {
                    let u = axis * (1.0 / axis.size());
                    Obb::rotated(
                        p.bounds,
                        pivot,
                        u,
                        (start_deg + (end_deg - start_deg) * t).to_radians(),
                    )
                }
                Motion::Translate { axis, travel } => {
                    let u = axis * (1.0 / axis.size());
                    Obb::translated(p.bounds, u * (travel.0 + (travel.1 - travel.0) * t))
                }
            };
            poses.push(obb);
        }
        for (pi, p) in moving.iter().enumerate() {
            for (oi, o) in obstacles.iter().enumerate() {
                if let Some(pen) = poses[pi].penetration(&Obb::from_box(o.bounds), p.clearance_mm) {
                    let entry = ref_hits.entry((pi, oi, false)).or_insert(0.0);
                    *entry = entry.max(pen);
                }
            }
        }
        for i in 0..moving.len() {
            for j in (i + 1)..moving.len() {
                let margin = moving[i].clearance_mm.max(moving[j].clearance_mm);
                if let Some(pen) = poses[i].penetration(&poses[j], margin) {
                    let entry = ref_hits.entry((i, j, true)).or_insert(0.0);
                    *entry = entry.max(pen);
                }
            }
        }
    }
    assert_eq!(report.collisions.len(), ref_hits.len());
    for (hit, (&(pi, oi, mv), &ref_pen)) in report.collisions.iter().zip(ref_hits.iter()) {
        assert_eq!(hit.moving_pair, mv);
        assert_eq!(hit.part, moving[pi].name);
        let expected_obs = if mv {
            &moving[oi].name
        } else {
            &obstacles[oi].name
        };
        assert_eq!(&hit.obstacle, expected_obs);
        assert!((hit.penetration_mm - ref_pen).abs() < 1e-9);
    }
}

#[test]
fn disassembly_sap_matches_bruteforce_variable_sizes() {
    let mut seed = 0x1234_5678_9ABC_DEF0u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        f64::from(u32::try_from(seed % 1000).unwrap_or(0)) / 25.0
    };
    let parts: Vec<AssyPart> = (0..28_usize)
        .map(|i| {
            let x = next();
            let y = next();
            let z = next();
            let w = 2.0 + super::usize_to_f64(i % 6) * 1.5;
            if i % 7 == 0 {
                AssyPart::fixed(format!("f{i}"), box3(x, y, z, x + w, y + w, z + w))
            } else {
                let dirs = vec![
                    RemoveDir::ALL[i % 6],
                    RemoveDir::ALL[(i + 2) % 6],
                    RemoveDir::ALL[(i + 4) % 6],
                ];
                AssyPart::removable(format!("p{i}"), box3(x, y, z, x + w, y + w, z + w), dirs)
                    .with_clearance(super::usize_to_f64(i % 3) * 0.5)
            }
        })
        .collect();
    let report = prove_disassembly(&parts);
    let mut remaining: Vec<usize> = (0..parts.len()).collect();
    let spans_ov = |la: f64, hi_a: f64, lb: f64, hi_b: f64, g: f64| {
        la < hi_b + g - 1e-9 && lb < hi_a + g - 1e-9
    };
    let blocks = |m: &Box3, o: &Box3, d: RemoveDir, g: f64| {
        let ox = spans_ov(m.low.x, m.high.x, o.low.x, o.high.x, g);
        let oy = spans_ov(m.low.y, m.high.y, o.low.y, o.high.y, g);
        let oz = spans_ov(m.low.z, m.high.z, o.low.z, o.high.z, g);
        match d {
            RemoveDir::PosX => oy && oz && o.high.x > m.low.x + 1e-9,
            RemoveDir::NegX => oy && oz && o.low.x < m.high.x - 1e-9,
            RemoveDir::PosY => ox && oz && o.high.y > m.low.y + 1e-9,
            RemoveDir::NegY => ox && oz && o.low.y < m.high.y - 1e-9,
            RemoveDir::PosZ => ox && oy && o.high.z > m.low.z + 1e-9,
            RemoveDir::NegZ => ox && oy && o.low.z < m.high.z - 1e-9,
        }
    };
    let mut expected_steps = Vec::new();
    loop {
        let pick = remaining.iter().copied().find_map(|i| {
            let p = &parts[i];
            if p.fixed {
                return None;
            }
            p.dirs
                .iter()
                .copied()
                .find(|&d| {
                    remaining.iter().copied().all(|j| {
                        i == j
                            || !blocks(
                                &p.bounds,
                                &parts[j].bounds,
                                d,
                                p.clearance_mm.max(parts[j].clearance_mm),
                            )
                    })
                })
                .map(|d| (i, d))
        });
        let Some((idx, dir)) = pick else {
            break;
        };
        expected_steps.push((parts[idx].name.clone(), dir));
        remaining.retain(|&x| x != idx);
    }
    let got_steps: Vec<(String, RemoveDir)> = report
        .steps
        .iter()
        .map(|s| (s.part.clone(), s.direction))
        .collect();
    assert_eq!(got_steps, expected_steps);
}
