use super::{GroupMeta, PHASES, SCALES, palette, same_angle, same_pitch, solve_groups};

enum Role {
    Body,
    Ring,
}

fn pitch_row(fine: f64) -> [f64; 4] {
    SCALES.map(|s| fine * s)
}

fn meta(area: f64, fines: &[f64], min_body: usize, role: Role) -> GroupMeta {
    GroupMeta {
        pitches: fines.iter().map(|&f| pitch_row(f)).collect(),
        area,
        min_body,
        is_ring: matches!(role, Role::Ring),
        cross: false,
    }
}

#[test]
fn contact_stack_zero_adjacent_same_angle_and_pitch() {
    let parts = [
        meta(1200.0, &[1.0], 0, Role::Body),
        meta(800.0, &[1.0], 1, Role::Body),
        meta(260.0, &[0.72], 2, Role::Ring),
        meta(180.0, &[0.72], 3, Role::Body),
        meta(640.0, &[1.0], 4, Role::Body),
        meta(920.0, &[1.0], 5, Role::Body),
    ];
    let adj = vec![
        vec![1, 2, 3, 5],
        vec![0, 2, 3],
        vec![0, 1, 3, 4],
        vec![0, 1, 2, 4, 5],
        vec![2, 3, 5],
        vec![0, 3, 4],
    ];
    let assigned = solve_groups(&parts, &adj);
    for (i, row) in adj.iter().enumerate() {
        let ti = assigned[i].expect("assigned");
        let (ai, si, _) = palette(ti);
        for &j in row {
            if j <= i {
                continue;
            }
            let tj = assigned[j].expect("assigned");
            let (aj, sj, _) = palette(tj);
            let pi = parts[i].pitches[0][0] * si;
            let pj = parts[j].pitches[0][0] * sj;
            assert!(
                !(same_angle(ai, aj) && same_pitch(pi, pj)),
                "parts {i} and {j} shared (angle, pitch): ({ai}, {pi}) vs ({aj}, {pj})"
            );
            assert!(
                !same_angle(ai, aj),
                "parts {i} and {j} shared angle {ai} in 6-part contact stack"
            );
        }
    }
}

#[test]
fn empty_fines_still_prevents_identical_angle_and_pitch_pairs() {
    let parts = [
        meta(500.0, &[], 0, Role::Body),
        meta(500.0, &[], 1, Role::Body),
        meta(500.0, &[], 2, Role::Body),
    ];
    let adj = vec![vec![1, 2], vec![0, 2], vec![0, 1]];
    let assigned = solve_groups(&parts, &adj);
    for (i, row) in adj.iter().enumerate() {
        let (ai, si, _) = palette(assigned[i].expect("assigned"));
        for &j in row {
            if j <= i {
                continue;
            }
            let (aj, sj, _) = palette(assigned[j].expect("assigned"));
            assert!(
                !(same_angle(ai, aj) && same_pitch(si, sj)),
                "parts {i} and {j} collided on empty fines"
            );
            assert!(!same_angle(ai, aj), "parts {i} and {j} shared angle");
        }
    }
}

#[test]
fn two_part_alternates_45_135_and_three_part_clique_separates_pitch_and_phase() {
    let pair = [
        meta(400.0, &[1.0], 0, Role::Body),
        meta(300.0, &[1.0], 1, Role::Body),
    ];
    let pair_adj = vec![vec![1], vec![0]];
    let pair_out = solve_groups(&pair, &pair_adj);
    let (a0, s0, p0) = palette(pair_out[0].expect("assigned"));
    let (a1, s1, p1) = palette(pair_out[1].expect("assigned"));
    assert!((a0.abs() - std::f64::consts::FRAC_PI_4).abs() < 1e-9);
    assert!((a1.abs() - std::f64::consts::FRAC_PI_4).abs() < 1e-9);
    assert!(a0 * a1 < 0.0);
    assert!(s0 > 0.0 && s1 > 0.0);
    assert!(p0.abs() < 1e-9 && p1.abs() < 1e-9);

    let tri = [
        meta(400.0, &[1.0], 0, Role::Body),
        meta(300.0, &[1.0], 1, Role::Body),
        meta(200.0, &[1.0], 2, Role::Body),
    ];
    let tri_adj = vec![vec![1, 2], vec![0, 2], vec![0, 1]];
    let tri_out = solve_groups(&tri, &tri_adj);
    let t = [0, 1, 2].map(|i| palette(tri_out[i].expect("assigned")));
    assert!(!same_angle(t[0].0, t[1].0));
    assert!(!same_angle(t[1].0, t[2].0));
    assert!(!same_angle(t[0].0, t[2].0));
    assert!((t[0].1 - t[1].1).abs() > 1e-6);
    assert!((t[1].1 - t[2].1).abs() > 1e-6);
    assert!((t[0].1 - t[2].1).abs() > 1e-6);
    assert!(
        t.iter()
            .any(|(_, _, phase)| (*phase - PHASES[1]).abs() < 1e-9 && (*phase - 0.5).abs() < 1e-9),
        "expected 0.5 pitch phase shift in 3-part clique, got {t:?}"
    );
}

#[test]
fn clamped_large_metal_pitches_never_alias_same_angle() {
    let clamped = [4.0, 4.0, 4.0, 4.3];
    let parts: Vec<GroupMeta> = (0..6)
        .map(|i| GroupMeta {
            pitches: vec![clamped],
            area: 5000.0 - f64::from(u32::try_from(i).unwrap_or(0)) * 200.0,
            min_body: i,
            is_ring: false,
            cross: false,
        })
        .collect();
    let adj: Vec<Vec<usize>> = (0..6)
        .map(|i| (0..6).filter(|&j| j != i).collect())
        .collect();
    let assigned = solve_groups(&parts, &adj);
    for (i, row) in adj.iter().enumerate() {
        let (ai, _, _) = palette(assigned[i].expect("assigned"));
        for &j in row {
            if j <= i {
                continue;
            }
            let (aj, _, _) = palette(assigned[j].expect("assigned"));
            assert!(
                !same_angle(ai, aj),
                "clamped walls {i} and {j} must not share angle {ai}"
            );
        }
    }
}

#[test]
fn angle_contrast_ranks_strictly_ahead_of_pitch_separation() {
    let parts = [
        meta(1200.0, &[1.0], 0, Role::Body),
        meta(1100.0, &[1.0], 1, Role::Body),
        meta(900.0, &[0.72], 2, Role::Body),
    ];
    let adj = vec![vec![1, 2], vec![0, 2], vec![0, 1]];
    let assigned = solve_groups(&parts, &adj);
    let angles: Vec<f64> = assigned
        .iter()
        .map(|s| palette(s.expect("assigned")).0)
        .collect();
    assert!(!same_angle(angles[0], angles[1]));
    assert!(!same_angle(angles[1], angles[2]));
    assert!(!same_angle(angles[0], angles[2]));
}
