use super::analyze;
use crate::finding::{RuleId, Status};
use crate::fixture;
use crate::profile::Profile;

#[test]
fn findings_are_deterministic_and_ordered() {
    let part = fixture::everything();
    let profile = fixture::profile();
    let first = analyze(&part, &profile).expect("a finite part");
    let second = analyze(&part, &profile).expect("a finite part");
    assert_eq!(first, second);
    let rules: Vec<RuleId> = first.iter().map(|finding| finding.rule).collect();
    let mut sorted = rules.clone();
    sorted.sort_unstable();
    assert_eq!(rules, sorted);
    assert_eq!(
        rules,
        [
            RuleId::WallThickness,
            RuleId::InternalFillet,
            RuleId::HoleDepthRatio,
            RuleId::DraftAngle,
            RuleId::Undercut,
        ]
    );
}

#[test]
fn a_stricter_profile_turns_a_pass_into_a_fail() {
    let part = fixture::part_with_wall(2.0);
    let process = fixture::profile().process;
    let mut loose = fixture::thresholds();
    loose.min_wall_mm = 1.5;
    let mut strict = fixture::thresholds();
    strict.min_wall_mm = 2.5;
    let loose = Profile::new("shop", process, "PA66", loose);
    let strict = Profile::new("shop", process, "PA66", strict);
    let passed = analyze(&part, &loose).expect("a finite part");
    let failed = analyze(&part, &strict).expect("a finite part");
    assert_eq!(
        passed.first().map(|finding| finding.status),
        Some(Status::Pass)
    );
    assert_eq!(
        failed.first().map(|finding| finding.status),
        Some(Status::Fail)
    );
}

#[test]
fn an_unusable_threshold_is_refused() {
    let part = fixture::part_with_wall(2.0);
    let mut thresholds = fixture::thresholds();
    thresholds.min_wall_mm = f64::NAN;
    let profile = Profile::new("shop", fixture::profile().process, "PA66", thresholds);
    assert!(analyze(&part, &profile).is_err());
}

#[test]
fn rules_are_gated_by_process() {
    use crate::profile::Process;

    let part = fixture::everything();
    let run = |process: Process| -> Vec<RuleId> {
        let profile = Profile::new("shop", process, "mat", fixture::thresholds());
        analyze(&part, &profile)
            .expect("a finite part")
            .into_iter()
            .map(|finding| finding.rule)
            .collect()
    };
    assert_eq!(run(Process::Printing), [RuleId::WallThickness]);
    assert_eq!(
        run(Process::CncMilling),
        [
            RuleId::WallThickness,
            RuleId::InternalFillet,
            RuleId::HoleDepthRatio,
        ]
    );
    assert_eq!(
        run(Process::SheetMetal),
        [
            RuleId::WallThickness,
            RuleId::InternalFillet,
            RuleId::HoleDepthRatio,
            RuleId::SheetBendRadius,
        ]
    );
    assert_eq!(
        run(Process::DieCasting),
        [
            RuleId::WallThickness,
            RuleId::InternalFillet,
            RuleId::HoleDepthRatio,
            RuleId::DraftAngle,
            RuleId::Undercut,
        ]
    );
}

#[test]
fn revolve_shaft_does_not_treat_centerline_axis_as_thin_wall() {
    use crate::geometry::{ArcPart, Section};

    let solid_shaft = ArcPart {
        name: "shaft".to_owned(),
        kind: "shaft".to_owned(),
        sections: vec![Section::Revolve {
            profile: vec![[0.0, 0.0], [50.0, 0.0], [50.0, 10.0], [0.0, 10.0]],
        }],
        features: Vec::new(),
    };
    let part = solid_shaft.to_part();
    assert_eq!(part.walls.len(), 1);
    assert!(
        (part.walls[0].thickness_mm - 50.0).abs() < 1e-9,
        "expected axial end-to-end distance 50.0 (not r=0 axis radius 10.0), got {:?}",
        part.walls
    );
}

#[test]
fn revolve_undercut_does_not_extrapolate_steep_taper_past_endpoint() {
    use crate::geometry::{ArcPart, Section};

    let part = ArcPart {
        name: "taper".to_owned(),
        kind: "pin".to_owned(),
        sections: vec![Section::Revolve {
            profile: vec![
                [0.0, 0.0],
                [10.0, 0.0],
                [10.0, 10.0],
                [5.0, 10.0],
                [5.0 - 2e-9, 20.0],
                [0.0, 20.0],
            ],
        }],
        features: Vec::new(),
    }
    .to_part();
    assert!(
        part.undercut_faces.is_empty(),
        "unexpected undercut {:?}",
        part.undercut_faces
    );
}

#[test]
fn pruned_wall_and_sweep_hidden_faces_match_bruteforce() {
    use crate::geometry::{ArcPart, Point, Section, Segment, segments, thinnest_wall};

    let profiles: Vec<Vec<Point>> = vec![
        vec![
            [0.0, 0.0],
            [60.0, 0.0],
            [60.0, 20.0],
            [40.0, 20.0],
            [40.0, 10.0],
            [20.0, 10.0],
            [20.0, 20.0],
            [0.0, 20.0],
        ],
        vec![
            [0.0, 0.0],
            [12.0, 0.0],
            [12.0, 15.0],
            [8.0, 15.0],
            [8.0, 6.0],
            [4.0, 6.0],
            [4.0, 18.0],
            [0.0, 18.0],
        ],
        vec![
            [0.0, 5.0],
            [10.0, 5.0],
            [10.0, 8.0],
            [6.0, 8.0],
            [6.0, 6.0],
            [3.0, 6.0],
            [3.0, 9.0],
            [0.0, 9.0],
        ],
    ];
    let eps = 1e-9;
    let radius_at_ref = |edges: &[Segment], z: f64| -> Option<f64> {
        let mut best: Option<f64> = None;
        for edge in edges {
            let (low, high) = (edge.a[0].min(edge.b[0]), edge.a[0].max(edge.b[0]));
            if z < low - eps || z > high + eps {
                continue;
            }
            let span = edge.b[0] - edge.a[0];
            let r = if span.abs() <= eps {
                edge.a[1].max(edge.b[1])
            } else {
                let t = ((z - edge.a[0]) / span).clamp(0.0, 1.0);
                edge.a[1] + t * (edge.b[1] - edge.a[1])
            };
            best = Some(best.map_or(r, |b| b.max(r)));
        }
        best
    };
    let max_beyond_ref = |edges: &[Segment], z: f64, above: bool| -> Option<f64> {
        let mut best: Option<f64> = None;
        for edge in edges {
            let (low, high) = (edge.a[0].min(edge.b[0]), edge.a[0].max(edge.b[0]));
            let ok = if above { high > z + eps } else { low < z - eps };
            if !ok {
                continue;
            }
            let clipped = radius_at_ref(&[*edge], z).unwrap_or(edge.a[1]);
            let ep = if above {
                if edge.a[0] > edge.b[0] {
                    edge.a[1]
                } else {
                    edge.b[1]
                }
            } else if edge.a[0] < edge.b[0] {
                edge.a[1]
            } else {
                edge.b[1]
            };
            let local = clipped.max(ep);
            best = Some(best.map_or(local, |b| b.max(local)));
        }
        best
    };
    for profile in profiles {
        let edges = segments(&profile);
        let expected_hidden: Vec<(u32, f64)> = edges
            .iter()
            .enumerate()
            .filter_map(|(idx, e)| {
                let mid = e.midpoint();
                if mid[1] <= eps {
                    return None;
                }
                let outer = radius_at_ref(&edges, mid[0]).is_some_and(|m| mid[1] >= m - eps);
                let up = max_beyond_ref(&edges, mid[0], true).is_some_and(|m| m > mid[1] + eps);
                let down = max_beyond_ref(&edges, mid[0], false).is_some_and(|m| m > mid[1] + eps);
                (outer && up && down).then_some((
                    u32::try_from(idx).unwrap_or(u32::MAX),
                    std::f64::consts::TAU * mid[1] * e.length(),
                ))
            })
            .collect();
        let part = ArcPart {
            name: "p".to_owned(),
            kind: "revolve".to_owned(),
            sections: vec![Section::Revolve {
                profile: profile.clone(),
            }],
            features: Vec::new(),
        }
        .to_part();
        let got_hidden: Vec<(u32, f64)> = part
            .undercut_faces
            .iter()
            .map(|u| (u.face.0, u.area_mm2))
            .collect();
        assert_eq!(got_hidden.len(), expected_hidden.len());
        for (g, e) in got_hidden.iter().zip(expected_hidden.iter()) {
            assert_eq!(g.0, e.0);
            assert!((g.1 - e.1).abs() < 1e-9);
        }
        assert!(thinnest_wall(&profile).is_some());
    }
}
