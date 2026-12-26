use std::collections::HashMap;

#[path = "tone/tests/gap.rs"]
mod gap;

use super::{
    TONE_COUNT, color_cut, color_cut_grouped, color_cut_scaled, color_views, inspect, loop_metrics,
    palette, recolor, solve,
};
use crate::camera::Camera;
use crate::flat::P2;
use crate::norm::{HATCH, SOFT_SOLID, SOLID};
use crate::section::Loop;
use crate::sheet::View;
use crate::sheet::hatch::Tone;
use arc_design::{Node, Value};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, Vertex};

fn poly(points: &[(f64, f64)]) -> Loop {
    points.iter().map(|(x, y)| (P2::new(*x, *y), 0.0)).collect()
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Loop {
    poly(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

fn color_of(colors: &[(usize, usize)], body: usize) -> usize {
    colors
        .iter()
        .find(|(idx, _)| *idx == body)
        .map(|(_, color)| *color)
        .unwrap_or(usize::MAX)
}

#[test]
fn palette_has_distinct_tuples() {
    let mut seen = Vec::new();
    for step in 0..TONE_COUNT {
        let (turn, scale, phase) = palette(step);
        let key = (turn.to_bits(), scale.to_bits(), phase.to_bits());
        assert!(!seen.contains(&key));
        seen.push(key);
    }
    assert_eq!(seen.len(), 72);
}

#[test]
fn two_touching_squares_get_opposite_angles() {
    let entries = vec![
        (0, vec![rect(0.0, 0.0, 10.0, 10.0)]),
        (1, vec![rect(10.0, 0.0, 20.0, 10.0)]),
    ];
    let colors = color_cut(&entries);
    let (a0, _, _) = palette(color_of(&colors, 0));
    let (a1, _, _) = palette(color_of(&colors, 1));
    assert!(a0 * a1 < 0.0);
}

#[test]
fn three_body_clique_gets_three_distinct_tuples() {
    let entries = vec![
        (0, vec![rect(0.0, 0.0, 10.0, 10.0)]),
        (1, vec![rect(10.0, 0.0, 20.0, 10.0)]),
        (2, vec![rect(5.0, 10.0, 15.0, 20.0)]),
    ];
    let colors = color_cut(&entries);
    let mut seen = Vec::new();
    for id in 0..3 {
        let (turn, scale, phase) = palette(color_of(&colors, id));
        let key = (turn.to_bits(), scale.to_bits(), phase.to_bits());
        assert!(!seen.contains(&key));
        seen.push(key);
    }
    assert_eq!(seen.len(), 3);
}

#[test]
fn four_body_clique_gets_four_distinct_tuples() {
    let cap = poly(&[
        (0.0, 10.0),
        (5.0, 10.0),
        (5.0, 20.0),
        (15.0, 20.0),
        (15.0, 10.0),
        (20.0, 10.0),
        (20.0, 25.0),
        (0.0, 25.0),
    ]);
    let entries = vec![
        (0, vec![rect(0.0, 0.0, 10.0, 10.0)]),
        (1, vec![rect(10.0, 0.0, 20.0, 10.0)]),
        (2, vec![rect(5.0, 10.0, 15.0, 20.0)]),
        (3, vec![cap]),
    ];
    let colors = color_cut(&entries);
    let mut seen = Vec::new();
    for id in 0..4 {
        let (turn, scale, phase) = palette(color_of(&colors, id));
        let key = (turn.to_bits(), scale.to_bits(), phase.to_bits());
        assert!(!seen.contains(&key));
        seen.push(key);
    }
    assert_eq!(seen.len(), 4);
}

#[test]
fn thin_loops_fill_solid_while_thick_plate_with_hole_stays_hatched() {
    let shim = rect(0.0, 0.0, 50.0, 1.5);
    let wall = rect(0.0, 10.0, 50.0, 12.0);
    let plate = rect(100.0, 0.0, 140.0, 40.0);
    let hole = rect(119.0, 19.0, 121.0, 21.0);
    let metal = Tone {
        body: 0,
        step: 0,
        slim: 40.0,
        cross: false,
        ..Tone::default()
    };
    let soft = Tone {
        body: 0,
        step: 0,
        slim: 40.0,
        cross: true,
        ..Tone::default()
    };
    const { assert!(SOLID <= 1.5 && SOLID >= 1.49) };
    const { assert!(SOFT_SOLID <= 1.5 && SOFT_SOLID >= 1.49) };
    let shim_hatches = metal.hatches(vec![shim], (1.0, HATCH));
    assert_eq!(shim_hatches.len(), 1);
    assert!(shim_hatches[0].gap.abs() < 1e-9);
    assert!(!shim_hatches[0].cross);
    let wall_hatches = metal.hatches(vec![wall], (1.0, HATCH));
    assert_eq!(wall_hatches.len(), 1);
    assert!(wall_hatches[0].gap > 0.0);
    let plate_hatches = soft.hatches(vec![plate, hole], (1.0, HATCH));
    assert_eq!(plate_hatches.len(), 1);
    assert_eq!(plate_hatches[0].loops.len(), 2);
    assert!(plate_hatches[0].gap > 0.0);
    assert!(plate_hatches[0].cross);
}

#[test]
fn mixed_body_partitions_thin_and_thick_islands_with_holes_attached() {
    let gasket = rect(0.0, 0.0, 60.0, 1.2);
    let block = rect(0.0, 10.0, 40.0, 50.0);
    let bore = rect(18.0, 28.0, 22.0, 32.0);
    let frame_outer = rect(60.0, 0.0, 100.0, 40.0);
    let frame_inner = rect(61.0, 1.0, 99.0, 39.0);
    let metal = Tone {
        body: 0,
        step: 0,
        slim: 40.0,
        cross: false,
        ..Tone::default()
    };
    let hatches = metal.hatches(
        vec![gasket, block, bore, frame_outer, frame_inner],
        (1.0, HATCH),
    );
    assert_eq!(hatches.len(), 2);
    assert!(hatches[0].gap.abs() < 1e-9);
    assert_eq!(hatches[0].loops.len(), 3);
    assert!(hatches[1].gap > 0.0);
    assert_eq!(hatches[1].loops.len(), 2);
}

#[test]
fn soft_seal_stays_cross_hatched_above_soft_solid_limit() {
    let gasket = rect(0.0, 0.0, 40.0, 1.5);
    let lip_seal = rect(0.0, 5.0, 40.0, 12.5);
    let soft = Tone {
        body: 0,
        step: 0,
        slim: 40.0,
        cross: true,
        ..Tone::default()
    };
    let solid = soft.hatches(vec![gasket], (1.0, HATCH));
    assert_eq!(solid.len(), 1);
    assert!(solid[0].gap.abs() < 1e-9);
    assert!(!solid[0].cross);
    let kept = soft.hatches(vec![lip_seal], (1.0, HATCH));
    assert_eq!(kept.len(), 1);
    assert!(kept[0].gap > 0.0);
    assert!(kept[0].cross);
}

#[test]
fn u_section_lip_seal_cross_hatches_at_half_scale_while_flat_gasket_stays_solid() {
    let seal_40 = poly(&[
        (0.0, 21.05),
        (1.672, 21.05),
        (5.32, 20.0),
        (6.143, 21.71),
        (5.76, 21.5),
        (4.88, 21.5),
        (1.672, 22.475),
        (1.672, 26.15),
        (7.6, 26.15),
        (7.6, 27.5),
        (0.0, 27.5),
    ]);
    let seal_half: Loop = seal_40
        .iter()
        .map(|(p, b)| (P2::new(p.x * 0.5, p.y * 0.5), *b))
        .collect();
    let gasket_half = rect(0.0, 0.0, 20.0, 0.75);
    let soft = Tone {
        step: 0,
        slim: 7.6,
        cross: true,
        ..Tone::default()
    };
    let solid = soft.hatches(vec![gasket_half], (0.5, HATCH));
    assert_eq!(solid.len(), 1);
    assert!(solid[0].gap.abs() < 1e-9 && !solid[0].cross);
    let full = soft.hatches(vec![seal_40], (1.0, HATCH));
    assert_eq!(full.len(), 1);
    assert!(full[0].gap > 0.0 && full[0].cross);
    let half = soft.hatches(vec![seal_half], (0.5, HATCH));
    assert_eq!(half.len(), 1);
    assert!(half[0].gap > 0.0 && half[0].gap <= 1.0 && half[0].cross);
}

#[test]
fn small_circular_metal_section_gets_fine_hatch() {
    let dowel = |r: f64| vec![(P2::new(-r, 0.0), 1.0), (P2::new(r, 0.0), 1.0)];
    let metal = Tone {
        step: 0,
        slim: 12.0,
        cross: false,
        ..Tone::default()
    };
    let half = metal.hatches(vec![dowel(3.0)], (0.5, (3.175, 2.2)));
    assert_eq!(half.len(), 1);
    assert!(
        half[0].gap > 0.0 && half[0].gap <= 1.0,
        "got gap={}",
        half[0].gap
    );
}

#[test]
fn paired_rings_share_fine_hatch_and_oppose_neighbors() {
    let entries = vec![
        (0, vec![rect(0.0, 0.0, 10.0, 10.0)]),
        (1, vec![rect(10.0, 0.0, 20.0, 10.0)]),
        (2, vec![rect(30.0, 0.0, 40.0, 10.0)]),
        (3, vec![rect(40.0, 0.0, 50.0, 10.0)]),
    ];
    let colors = color_cut_grouped(&entries, &[None, Some(0), Some(0), None]);
    let c_axle = palette(color_of(&colors, 0));
    let c_in = palette(color_of(&colors, 1));
    let c_out = palette(color_of(&colors, 2));
    let c_shell = palette(color_of(&colors, 3));
    assert_eq!(c_in.0.to_bits(), c_out.0.to_bits());
    assert_eq!(c_in.1.to_bits(), c_out.1.to_bits());
    assert_eq!(c_in.2.to_bits(), c_out.2.to_bits());
    assert!((c_in.1 - 0.72).abs() < 1e-9);
    assert!(c_in.0 * c_axle.0 < 0.0);
    assert!(c_out.0 * c_shell.0 < 0.0);
}

fn turn_body(path: &str, leaf_path: &str, r_in: f64, r_out: f64) -> Body {
    let vertices = [(0.0, r_in), (16.0, r_in), (16.0, r_out), (0.0, r_out)]
        .into_iter()
        .map(|(x, y)| Vertex { x, y, bulge: 0.0 })
        .collect();
    let outline = Outline { vertices };
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(
            leaf_path.to_owned(),
            Shape::Turn {
                outline,
                sweep: std::f64::consts::TAU,
            },
            Pose::default(),
        )],
    }
}

fn plain_node(of: &str, path: &str, facts: Vec<(&str, Value)>) -> Node {
    let mut made = Node::told(of, path.to_owned(), facts);
    made.name = path.rsplit('.').next().unwrap_or(path).to_owned();
    made
}

fn ring_node(path: &str, role: &str) -> Node {
    plain_node(
        "revolve",
        path,
        vec![(
            "cad",
            Value::Record(vec![("ring".to_owned(), Value::Text(role.to_owned()))]),
        )],
    )
}

#[test]
fn color_views_pairs_sibling_ring_hints_per_instance() {
    let mut root = plain_node("part", "asm", Vec::new());
    let mut unit = plain_node("part", "asm.unit", Vec::new());
    unit.nodes.push(ring_node("asm.unit.inner", "inner"));
    unit.nodes.push(ring_node("asm.unit.outer", "outer"));
    root.nodes.push(unit);
    let bodies = vec![
        turn_body("asm.axle", "asm.axle", 0.0, 20.0),
        turn_body("asm.unit.inner#1", "asm.unit.inner", 20.0, 26.0),
        turn_body("asm.unit.outer#1", "asm.unit.outer", 36.0, 42.0),
        turn_body("asm.shell", "asm.shell", 42.0, 55.0),
    ];
    let Some(camera) = Camera::named("front") else {
        panic!("missing front camera");
    };
    let mut view = View {
        name: "section".to_owned(),
        camera,
        strokes: Vec::new(),
        shades: Vec::new(),
        cut: vec![
            (
                Tone {
                    step: 0,
                    slim: 0.0,
                    cross: false,
                    body: 0,
                    ring: None,
                },
                vec![rect(0.0, 0.0, 16.0, 20.0)],
            ),
            (
                Tone {
                    step: 1,
                    slim: 0.0,
                    cross: false,
                    body: 1,
                    ring: None,
                },
                vec![rect(0.0, 20.0, 16.0, 26.0)],
            ),
            (
                Tone {
                    step: 2,
                    slim: 0.0,
                    cross: false,
                    body: 2,
                    ring: None,
                },
                vec![rect(0.0, 36.0, 16.0, 42.0)],
            ),
            (
                Tone {
                    step: 3,
                    slim: 0.0,
                    cross: false,
                    body: 3,
                    ring: None,
                },
                vec![rect(0.0, 42.0, 16.0, 55.0)],
            ),
        ],
        centers: Vec::new(),
        sizes: Vec::new(),
        title: None,
        cell: (0, 0),
        planes: Vec::new(),
        at: None,
        scale: None,
        fold: None,
        tips: Vec::new(),
        traces: Vec::new(),
        axes: Vec::new(),
        faced: Vec::new(),
        owners: Vec::new(),
        marks: Vec::new(),
        sketch: None,
        note: None,
    };
    color_views(&root, &bodies, std::slice::from_mut(&mut view));
    let t_axle = palette(view.cut[0].0.step);
    let t_in = palette(view.cut[1].0.step);
    let t_out = palette(view.cut[2].0.step);
    let t_shell = palette(view.cut[3].0.step);
    assert_eq!(view.cut[1].0.step, view.cut[2].0.step);
    assert!((t_in.1 - 0.72).abs() < 1e-9);
    assert!(t_in.0 * t_axle.0 < 0.0);
    assert!(t_out.0 * t_shell.0 < 0.0);
}

#[test]
fn loop_metrics_guards_huge_bulge_and_holds_loop_skips_shared_corner() {
    let huge = vec![(P2::new(0.0, 0.0), 1e18), (P2::new(10.0, 0.0), 0.0)];
    let (area, perim) = loop_metrics(&huge);
    assert!(area.is_finite());
    assert!(perim.is_finite());

    let outer = rect(0.0, 0.0, 20.0, 20.0);
    let touching = rect(0.0, 0.0, -5.0, -5.0);
    let inscribed = poly(&[(10.0, 0.0), (20.0, 10.0), (10.0, 20.0), (0.0, 10.0)]);
    let infos = inspect(&[outer, touching, inscribed]);
    assert_eq!(infos[1].depth, 0);
    assert_eq!(infos[2].depth, 1);
}

#[test]
fn flange_collar_sleeve_bipartite_and_clique_angles() {
    let chain = vec![
        (0, vec![rect(0.0, 0.0, 12.0, 20.0)]),
        (1, vec![rect(12.0, 4.0, 24.0, 16.0)]),
        (2, vec![rect(24.0, 6.0, 38.0, 14.0)]),
    ];
    let colors = color_cut(&chain);
    let (a0, _, ph0) = palette(color_of(&colors, 0));
    let (a1, _, ph1) = palette(color_of(&colors, 1));
    let (a2, _, ph2) = palette(color_of(&colors, 2));
    assert!(a0 * a1 < 0.0 && a1 * a2 < 0.0);
    assert!(ph0.abs() < 1e-9 && ph1.abs() < 1e-9 && ph2.abs() < 1e-9);

    let clique = vec![
        (0, vec![rect(0.0, 0.0, 20.0, 10.0)]),
        (1, vec![rect(0.0, 10.0, 10.0, 20.0)]),
        (2, vec![rect(10.0, 10.0, 20.0, 20.0)]),
    ];
    let colors = color_cut(&clique);
    let t0 = palette(color_of(&colors, 0));
    let t1 = palette(color_of(&colors, 1));
    let t2 = palette(color_of(&colors, 2));
    let pos = [t0.0, t1.0, t2.0].iter().filter(|a| **a > 0.0).count();
    assert!(pos == 1 || pos == 2);
    assert!((t0.1 - t1.1).abs() > 1e-6);
    assert!((t1.1 - t2.1).abs() > 1e-6);
    assert!((t0.1 - t2.1).abs() > 1e-6);
}

#[test]
fn medium_thin_and_thick_neighbors_never_alias_resolved_hatch() {
    let entries = vec![
        (0, vec![rect(0.0, 0.0, 10.0, 10.0)]),
        (1, vec![rect(10.0, 0.0, 20.0, 10.0)]),
        (2, vec![rect(5.0, 10.0, 15.0, 20.0)]),
        (3, vec![rect(0.0, 10.0, 5.0, 20.0)]),
        (4, vec![rect(15.0, 10.0, 20.0, 20.0)]),
        (5, vec![rect(0.0, 20.0, 20.0, 30.0)]),
    ];
    let fines: HashMap<usize, f64> = [
        (0, 1.0),
        (1, 0.72),
        (2, 0.48),
        (3, 1.0),
        (4, 0.72),
        (5, 0.48),
    ]
    .into_iter()
    .collect();
    let colors: HashMap<usize, usize> = color_cut_scaled(&entries, &[], &fines, 1.0)
        .into_iter()
        .collect();
    let regions = super::build_regions(&entries);
    let adj = super::adjacency(&regions, solve::touch_eps(1.0));
    for (i, row) in adj.iter().enumerate() {
        for &j in row {
            if j <= i {
                continue;
            }
            let (ai, si, _) = palette(colors[&i]);
            let (aj, sj, _) = palette(colors[&j]);
            let pi = fines[&i] * si;
            let pj = fines[&j] * sj;
            assert!(
                !(solve::same_angle(ai, aj) && solve::same_pitch(pi, pj)),
                "bodies {i} and {j} collided on ({ai}, {pi}) vs ({aj}, {pj})"
            );
        }
    }
}

#[test]
fn degree_eight_hub_has_zero_resolved_hatch_collisions() {
    let hub = rect(10.0, 10.0, 50.0, 50.0);
    let mut entries = vec![(0, vec![hub])];
    let ring = [
        rect(0.0, 10.0, 10.0, 30.0),
        rect(0.0, 30.0, 10.0, 50.0),
        rect(10.0, 50.0, 30.0, 60.0),
        rect(30.0, 50.0, 50.0, 60.0),
        rect(50.0, 30.0, 60.0, 50.0),
        rect(50.0, 10.0, 60.0, 30.0),
        rect(30.0, 0.0, 50.0, 10.0),
        rect(10.0, 0.0, 30.0, 10.0),
    ];
    for (idx, lp) in ring.into_iter().enumerate() {
        entries.push((idx + 1, vec![lp]));
    }
    let fines: HashMap<usize, f64> = (0..entries.len()).map(|i| (i, 1.0)).collect();
    let colors: HashMap<usize, usize> = color_cut_scaled(&entries, &[], &fines, 1.0)
        .into_iter()
        .collect();
    let regions = super::build_regions(&entries);
    let adj = super::adjacency(&regions, solve::touch_eps(1.0));
    for (i, row) in adj.iter().enumerate() {
        for &j in row {
            if j <= i {
                continue;
            }
            let (ai, si, _) = palette(colors[&i]);
            let (aj, sj, _) = palette(colors[&j]);
            assert!(
                !(solve::same_angle(ai, aj) && solve::same_pitch(si, sj)),
                "bodies {i} and {j} collided on ({ai}, {si}) vs ({aj}, {sj})"
            );
        }
    }
    let mut clique_entries = vec![(0, vec![rect(0.0, 0.0, 80.0, 10.0)])];
    for k in 0..8 {
        let x0 = f64::from(u32::try_from(k).unwrap_or(0)) * 10.0;
        clique_entries.push((k + 1, vec![rect(x0, 10.0, x0 + 10.0, 20.0)]));
    }
    let hub_colors: HashMap<usize, usize> = color_cut_scaled(&clique_entries, &[], &fines, 1.0)
        .into_iter()
        .collect();
    let hub_pair = palette(hub_colors[&0]);
    for k in 1..=8 {
        let nb_pair = palette(hub_colors[&k]);
        assert!(
            !(solve::same_angle(hub_pair.0, nb_pair.0) && solve::same_pitch(hub_pair.1, nb_pair.1)),
            "hub collided with spoke {k}"
        );
    }
}

#[test]
fn scaled_down_clearance_links_neighbors_and_recolors_at_paper_scale() {
    let cut = vec![
        (
            Tone {
                step: 0,
                slim: 30.0,
                cross: false,
                body: 0,
                ring: None,
            },
            vec![rect(0.0, 0.0, 20.0, 20.0)],
        ),
        (
            Tone {
                step: 0,
                slim: 14.0,
                cross: false,
                body: 1,
                ring: None,
            },
            vec![rect(20.6, 0.0, 40.0, 20.0)],
        ),
    ];
    let half_scale = recolor(&cut, 0.5);
    let h0 = half_scale[0].hatches(vec![rect(0.0, 0.0, 20.0, 20.0)], (0.5, HATCH));
    let h1 = half_scale[1].hatches(vec![rect(20.6, 0.0, 40.0, 20.0)], (0.5, HATCH));
    assert!(
        !(solve::same_angle(h0[0].turn, h1[0].turn) && solve::same_pitch(h0[0].gap, h1[0].gap)),
        "0.6mm clearance at 1:2 scale must not emit identical resolved hatch"
    );
}

#[test]
fn adjacent_bearing_races_and_neighbors_never_share_hatch_angle() {
    let entries = vec![
        (0, vec![rect(0.0, 20.0, 18.0, 28.0)]),
        (1, vec![rect(0.0, 42.0, 18.0, 50.0)]),
        (2, vec![rect(18.0, 20.0, 36.0, 28.0)]),
        (3, vec![rect(18.0, 42.0, 36.0, 50.0)]),
        (4, vec![rect(0.0, 50.0, 44.0, 62.0)]),
        (5, vec![rect(36.0, 20.0, 50.0, 28.0)]),
        (6, vec![rect(36.0, 36.0, 48.0, 50.0)]),
    ];
    let colors: HashMap<usize, usize> = color_cut_grouped(
        &entries,
        &[Some(0), Some(0), Some(1), Some(1), None, None, None],
    )
    .into_iter()
    .collect();
    let regions = super::build_regions(&entries);
    let adj = super::adjacency(&regions, solve::touch_eps(1.0));
    let mut ring_of = HashMap::new();
    ring_of.insert(0, 0);
    ring_of.insert(1, 0);
    ring_of.insert(2, 1);
    ring_of.insert(3, 1);
    for (i, row) in adj.iter().enumerate() {
        for &j in row {
            if j <= i || (ring_of.contains_key(&i) && ring_of.get(&i) == ring_of.get(&j)) {
                continue;
            }
            let (ai, _, _) = palette(colors[&i]);
            let (aj, _, _) = palette(colors[&j]);
            assert!(
                !solve::same_angle(ai, aj),
                "bodies {i} and {j} shared angle {ai}"
            );
        }
    }
    assert_eq!(colors[&0], colors[&1]);
    assert_eq!(colors[&2], colors[&3]);
}

#[test]
fn cross_hatched_neighbor_avoids_parallel_angles_with_touching_solid() {
    let entries = vec![
        (0, vec![rect(0.0, 0.0, 10.0, 10.0)]),
        (1, vec![rect(10.0, 0.0, 20.0, 10.0)]),
    ];
    let styles: HashMap<usize, super::BodyStyle> = [
        (
            0,
            super::BodyStyle {
                fine: 1.0,
                cross: false,
            },
        ),
        (
            1,
            super::BodyStyle {
                fine: 0.72,
                cross: true,
            },
        ),
    ]
    .into_iter()
    .collect();
    let colors: HashMap<usize, usize> = super::color_cut_styled(&entries, &[], &styles, 1.0)
        .into_iter()
        .collect();
    let (a0, _, _) = palette(colors[&0]);
    let (a1, _, _) = palette(colors[&1]);
    assert!(!solve::same_angle(a0, a1));
    assert!(!solve::same_angle(a0, a1 + std::f64::consts::FRAC_PI_2));
}
