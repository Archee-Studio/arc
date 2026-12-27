use std::collections::HashMap;

use super::super::{color_cut_grouped, palette, solve};
use super::rect;

#[test]
fn tight_clearance_bearing_race_and_flinger_do_not_share_hatch_angle() {
    let entries = vec![
        (0, vec![rect(0.0, 17.5, 17.0, 23.4)]),
        (1, vec![rect(0.0, 30.1, 17.0, 36.0)]),
        (2, vec![rect(17.45, 29.0, 22.0, 38.0)]),
    ];
    let colors: HashMap<usize, usize> = color_cut_grouped(&entries, &[Some(0), Some(0), None])
        .into_iter()
        .collect();
    assert_eq!(colors[&0], colors[&1]);
    let (a_race, _, _) = palette(colors[&1]);
    let (a_flinger, _, _) = palette(colors[&2]);
    assert!(
        !solve::same_angle(a_race, a_flinger),
        "0.45mm clearance between bearing outer race and flinger must avoid same hatch angle"
    );
}

#[test]
fn small_metal_section_scales_pitch_with_floor_and_keeps_gasket_solid() {
    use crate::norm::HATCH;
    use crate::sheet::hatch::Tone;

    let metal = Tone {
        step: 0,
        slim: 20.0,
        cross: false,
        ..Tone::default()
    };
    let race_half = metal.hatches(vec![rect(0.0, 0.0, 9.0, 3.0)], (0.5, HATCH));
    assert_eq!(race_half.len(), 1);
    assert!(
        (race_half[0].gap - 1.2).abs() < 1e-6,
        "got {}",
        race_half[0].gap
    );

    let race_full = metal.hatches(vec![rect(0.0, 0.0, 18.0, 6.0)], (1.0, HATCH));
    assert_eq!(race_full.len(), 1);
    assert!(
        (race_full[0].gap - 1.5).abs() < 1e-6,
        "got {}",
        race_full[0].gap
    );

    let narrow_sleeve = Tone {
        step: 1 + 6,
        slim: 4.0,
        cross: false,
        ..Tone::default()
    };
    let sleeve_hatches = narrow_sleeve.hatches(vec![rect(0.0, 0.0, 12.0, 2.5)], (0.5, HATCH));
    assert_eq!(sleeve_hatches.len(), 1);
    assert!(
        sleeve_hatches[0].gap >= 1.2,
        "narrow sleeve collapsed below 1.2mm floor: {}",
        sleeve_hatches[0].gap
    );

    let housing = metal.hatches(vec![rect(0.0, 0.0, 60.0, 30.0)], (1.0, HATCH));
    assert_eq!(housing.len(), 1);
    assert!(
        housing[0].gap > race_full[0].gap,
        "housing {} must be coarser than race {}",
        housing[0].gap,
        race_full[0].gap
    );

    let gasket = metal.hatches(vec![rect(0.0, 0.0, 40.0, 1.5)], (1.0, HATCH));
    assert_eq!(gasket.len(), 1);
    assert!(gasket[0].gap.abs() < 1e-9);
}

#[test]
fn stepped_cap_and_sleeve_hatch_while_flat_gasket_stays_solid() {
    use crate::norm::HATCH;
    use crate::sheet::hatch::Tone;

    let metal = Tone {
        step: 0,
        slim: 24.0,
        cross: false,
        ..Tone::default()
    };
    let sleeve = metal.hatches(vec![rect(0.0, 0.0, 1.8, 6.0)], (0.5, HATCH));
    assert_eq!(sleeve.len(), 1);
    assert!(sleeve[0].gap >= 1.2, "got {}", sleeve[0].gap);

    let cap_profile = super::poly(&[
        (0.0, 0.0),
        (1.3, 0.0),
        (1.3, 4.7),
        (10.7, 4.7),
        (10.7, 0.0),
        (12.0, 0.0),
        (12.0, 6.0),
        (0.0, 6.0),
    ]);
    let cap = metal.hatches(vec![cap_profile], (0.5, HATCH));
    assert_eq!(cap.len(), 1);
    assert!(cap[0].gap >= 1.2, "got {}", cap[0].gap);

    let gasket = metal.hatches(vec![rect(0.0, 0.0, 40.0, 1.5)], (1.0, HATCH));
    assert_eq!(gasket.len(), 1);
    assert!(gasket[0].gap.abs() < 1e-9);
}

#[test]
fn parts_separated_by_solid_gasket_or_narrow_clearance_get_contrasting_angles() {
    use super::super::recolor;
    use crate::sheet::hatch::Tone;

    let cut = vec![
        (
            Tone {
                step: 0,
                slim: 14.0,
                cross: false,
                body: 0,
                ring: None,
            },
            vec![rect(0.0, 0.0, 12.0, 20.0)],
        ),
        (
            Tone {
                step: 0,
                slim: 1.5,
                cross: false,
                body: 1,
                ring: None,
            },
            vec![rect(12.0, 0.0, 13.5, 20.0)],
        ),
        (
            Tone {
                step: 0,
                slim: 14.0,
                cross: false,
                body: 2,
                ring: None,
            },
            vec![rect(13.5, 0.0, 25.5, 20.0)],
        ),
    ];
    let colored = recolor(&cut, 0.5);
    let (a0, _, _) = palette(colored[0].step);
    let (a2, _, _) = palette(colored[2].step);
    assert!(
        !solve::same_angle(a0, a2),
        "metal sections across a solid gasket must contrast: {a0} vs {a2}"
    );

    let spaced = vec![
        (
            Tone {
                step: 0,
                slim: 12.0,
                cross: false,
                body: 0,
                ring: None,
            },
            vec![rect(0.0, 0.0, 21.0, 12.0)],
        ),
        (
            Tone {
                step: 0,
                slim: 12.0,
                cross: false,
                body: 1,
                ring: None,
            },
            vec![rect(22.75, 0.0, 44.0, 12.0)],
        ),
    ];
    let spaced_colored = recolor(&spaced, 0.5);
    let (s0, _, _) = palette(spaced_colored[0].step);
    let (s1, _, _) = palette(spaced_colored[1].step);
    assert!(
        !solve::same_angle(s0, s1),
        "0.875mm paper gap at 1:2 scale must contrast: {s0} vs {s1}"
    );
}

#[test]
fn disjoint_metal_islands_of_one_body_share_uniform_pitch() {
    use crate::norm::HATCH;
    use crate::sheet::hatch::Tone;

    let body = Tone {
        step: 0,
        slim: 20.0,
        cross: false,
        ..Tone::default()
    };
    let large = rect(0.0, 0.0, 16.0, 60.0);
    let wedge = super::poly(&[(28.0, 0.0), (32.2, 0.0), (28.0, 10.0)]);
    let hatches = body.hatches(vec![large, wedge], (1.0, HATCH));
    assert_eq!(hatches.len(), 1);
    assert_eq!(hatches[0].loops.len(), 2);
    assert!(
        (hatches[0].gap - 2.5).abs() < 1e-6,
        "got {}",
        hatches[0].gap
    );

    let small_a = rect(0.0, 0.0, 18.0, 6.0);
    let small_b = rect(0.0, 12.0, 12.0, 15.0);
    let small_hatches = body.hatches(vec![small_a, small_b], (1.0, HATCH));
    assert_eq!(small_hatches.len(), 1);
    assert_eq!(small_hatches[0].loops.len(), 2);
    assert!(
        (small_hatches[0].gap - 1.5).abs() < 1e-6,
        "got {}",
        small_hatches[0].gap
    );
}

#[test]
fn large_metal_sections_scale_smoothly_to_iso128_large_pitch_cap() {
    use crate::norm::HATCH;
    use crate::sheet::hatch::Tone;

    let body = Tone {
        step: 0,
        slim: 20.0,
        cross: false,
        ..Tone::default()
    };
    let reduced = Tone {
        step: 6,
        slim: 20.0,
        cross: false,
        ..Tone::default()
    };
    let medium = body.hatches(vec![rect(0.0, 0.0, 20.0, 60.0)], (1.0, HATCH));
    assert!((medium[0].gap - 2.5).abs() < 1e-6, "got {}", medium[0].gap);

    let mid_wall = body.hatches(vec![rect(0.0, 0.0, 40.0, 120.0)], (1.0, HATCH));
    assert!(
        mid_wall[0].gap > 3.2 && mid_wall[0].gap < 4.5,
        "expected smooth mid-large pitch, got {}",
        mid_wall[0].gap
    );

    let giant = body.hatches(vec![rect(0.0, 0.0, 120.0, 180.0)], (1.0, HATCH));
    assert!((giant[0].gap - 4.5).abs() < 1e-6, "got {}", giant[0].gap);

    let giant_reduced = reduced.hatches(vec![rect(0.0, 0.0, 120.0, 180.0)], (1.0, (2.2, 1.6)));
    assert!(
        (giant_reduced[0].gap - 4.5).abs() < 1e-6,
        "expected reduced large housing to reach 4.5mm cap, got {}",
        giant_reduced[0].gap
    );

    let giant_with_island = body.hatches(
        vec![rect(0.0, 0.0, 120.0, 180.0), rect(150.0, 0.0, 160.0, 25.0)],
        (1.0, HATCH),
    );
    assert_eq!(giant_with_island.len(), 1);
    assert_eq!(giant_with_island[0].loops.len(), 2);
    assert!(
        (giant_with_island[0].gap - 4.5).abs() < 1e-6,
        "got {}",
        giant_with_island[0].gap
    );

    let hollow_cap = super::poly(&[
        (0.0, 0.0),
        (40.0, 0.0),
        (40.0, 32.0),
        (36.0, 32.0),
        (36.0, 4.0),
        (4.0, 4.0),
        (4.0, 32.0),
        (0.0, 32.0),
    ]);
    let cap_hatches = body.hatches(vec![hollow_cap], (1.0, HATCH));
    assert!(
        (cap_hatches[0].gap - 2.5).abs() < 1e-6,
        "small hollow cap must stay at 2.5mm, got {}",
        cap_hatches[0].gap
    );

    let gasket = body.hatches(vec![rect(0.0, 0.0, 80.0, 1.5)], (1.0, HATCH));
    assert!(gasket[0].gap.abs() < 1e-9);
}

#[test]
fn fallback_ring_angle_contrasts_strongly_against_larger_enclosing_housing() {
    use std::f64::consts::PI;

    let housing = rect(0.0, 0.0, 100.0, 60.0);
    let cover = rect(0.0, 60.0, 35.0, 78.0);
    let ring = rect(35.0, 60.0, 55.0, 72.0);
    let entries = vec![(0, vec![housing]), (1, vec![cover]), (2, vec![ring])];
    let colors: HashMap<usize, usize> = color_cut_grouped(&entries, &[None, None, Some(0)])
        .into_iter()
        .collect();
    let (a_housing, _, _) = palette(colors[&0]);
    let (a_cover, _, _) = palette(colors[&1]);
    let (a_ring, _, _) = palette(colors[&2]);
    let sep = |a: f64, b: f64| {
        let diff = (a - b).rem_euclid(PI);
        diff.min(PI - diff)
    };
    assert!(!solve::same_angle(a_housing, a_cover));
    assert!(!solve::same_angle(a_housing, a_ring));
    assert!(!solve::same_angle(a_cover, a_ring));
    assert!(
        sep(a_ring, a_housing) >= PI / 3.0,
        "expected ring {a_ring:.3} to contrast strongly against larger housing {a_housing:.3}"
    );
}

#[test]
fn small_scale_assembly_gap_and_nested_solid_get_contrasting_angles() {
    use super::super::recolor;
    use crate::check::prove_hatch_alternation;
    use crate::norm::HATCH;
    use crate::paper::{Hatch, Item, Sheet};
    use crate::sheet::hatch::Tone;

    let cut_small_scale = vec![
        (
            Tone {
                step: 0,
                slim: 40.0,
                cross: false,
                body: 0,
                ring: None,
            },
            vec![rect(0.0, 0.0, 100.0, 100.0)],
        ),
        (
            Tone {
                step: 0,
                slim: 40.0,
                cross: false,
                body: 1,
                ring: None,
            },
            vec![rect(104.0, 0.0, 200.0, 100.0)],
        ),
    ];
    let colored = recolor(&cut_small_scale, 0.1);
    let (a0, _, _) = palette(colored[0].step);
    let (a1, _, _) = palette(colored[1].step);
    assert!(
        !solve::same_angle(a0, a1),
        "0.4mm paper gap at 1:10 scale must contrast: {a0} vs {a1}"
    );

    let nested = vec![
        (
            Tone {
                step: 0,
                slim: 40.0,
                cross: false,
                body: 0,
                ring: None,
            },
            vec![rect(0.0, 0.0, 100.0, 100.0)],
        ),
        (
            Tone {
                step: 0,
                slim: 20.0,
                cross: false,
                body: 1,
                ring: None,
            },
            vec![rect(30.0, 30.0, 70.0, 70.0)],
        ),
    ];
    let nested_colored = recolor(&nested, 1.0);
    let (n0, _, _) = palette(nested_colored[0].step);
    let (n1, _, _) = palette(nested_colored[1].step);
    assert!(
        !solve::same_angle(n0, n1),
        "nested solid region must contrast: {n0} vs {n1}"
    );

    let mut sheet = Sheet::blank(1.0);
    sheet.width = 297.0;
    sheet.height = 210.0;
    sheet.items.push(Item::Hatch(Hatch {
        loops: vec![rect(10.0, 10.0, 50.0, 11.0)],
        turn: std::f64::consts::FRAC_PI_4,
        gap: 0.0,
        cross: false,
        phase: 0.0,
        origin: crate::flat::P2::default(),
    }));
    sheet.items.push(Item::Hatch(Hatch {
        loops: vec![rect(10.0, 11.0, 50.0, 12.0)],
        turn: std::f64::consts::FRAC_PI_4,
        gap: 0.0,
        cross: false,
        phase: 0.0,
        origin: crate::flat::P2::default(),
    }));
    let report = prove_hatch_alternation(&sheet);
    assert!(
        report.is_clean(),
        "adjacent solid fills have no hatch angle: {report:?}"
    );
    let h0 = nested_colored[0].hatches(vec![rect(0.0, 0.0, 100.0, 100.0)], (1.0, HATCH));
    let h1 = nested_colored[1].hatches(vec![rect(30.0, 30.0, 70.0, 70.0)], (1.0, HATCH));
    assert!(!solve::same_angle(h0[0].turn, h1[0].turn));
}

#[test]
fn a_region_with_holes_is_black_only_when_it_is_thin_everywhere() {
    use crate::norm::HATCH;
    use crate::section::Loop;
    use crate::sheet::hatch::Tone;

    let metal = Tone {
        slim: 40.0,
        ..Tone::default()
    };
    let gaps = |loops: Vec<Loop>| -> Vec<f64> {
        let hatches = metal.hatches(loops, (1.0, HATCH));
        hatches.iter().map(|hatch| hatch.gap).collect()
    };
    let shell = || vec![rect(0.0, 0.0, 90.0, 60.0), rect(1.2, 1.2, 88.8, 58.8)];
    assert_eq!(gaps(shell()), vec![0.0]);
    let slots = (0..14).map(|at| {
        let from = f64::from(at).mul_add(6.0, 11.0);
        rect(from, 1.2, from + 4.8, 58.8)
    });
    let ribbed: Vec<Loop> = std::iter::once(rect(0.0, 0.0, 96.0, 60.0))
        .chain(slots)
        .collect();
    assert!(gaps(ribbed).iter().all(|gap| *gap > 0.0));
}
