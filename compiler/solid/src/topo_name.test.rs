use super::{
    Axis, AxisEnd, EvolutionKind, FaceForm, FaceMeta, FallbackStatus, FeatureId, Resolution,
    Selector, ShapeHistoryBuilder, ShapeHistoryCsr, SortOrder, TopoArena, TopoId, TopoKind,
    TopoNameError, parse_tag, resolve_with_fallback, select_faces,
};

fn planar_face(id: TopoId, centroid: [f64; 3], normal: [f64; 3], area: f64) -> FaceMeta {
    FaceMeta {
        id,
        centroid,
        normal,
        area,
        is_planar: FaceForm::Planar,
    }
}

#[test]
fn arena_interning_formatting_parsing_and_made_by() {
    let mut arena = TopoArena::with_capacity(8, 8);
    let f1_top = arena.intern("F1:extrude:top", TopoKind::Face).unwrap();
    let f1_top_dup = arena.intern("F1:extrude:top", TopoKind::Face).unwrap();
    let f2_wall = arena.intern("F2:cut:wall:0", TopoKind::Face).unwrap();
    let f3_edge = arena.intern("F3:fillet:blend:e2", TopoKind::Edge).unwrap();
    assert_eq!(f1_top, f1_top_dup);
    assert_ne!(f1_top, f2_wall);
    assert_eq!(arena.len(), 3);
    assert_eq!(arena.made_by(f1_top), Some(FeatureId(1)));
    assert_eq!(arena.made_by(f2_wall), Some(FeatureId(2)));
    assert_eq!(arena.made_by(f3_edge), Some(FeatureId(3)));
    assert_eq!(arena.made_by(TopoId(999)), None);
    assert_eq!(arena.kind(f3_edge), Some(TopoKind::Edge));
    assert_eq!(arena.format_tag(f1_top).as_deref(), Some("F1:extrude:top"));
    assert_eq!(arena.format_tag(f2_wall).as_deref(), Some("F2:cut:wall:0"));
    assert_eq!(arena.lookup("F2:cut:wall:0", TopoKind::Face), Some(f2_wall));
    assert_eq!(arena.lookup("F2:cut:wall:0", TopoKind::Edge), None);

    let parsed = parse_tag("F12:pocket:side:3").unwrap();
    assert_eq!(parsed.feature, FeatureId(12));
    assert_eq!(parsed.op, "pocket");
    assert_eq!(parsed.role, "side");
    assert_eq!(parsed.idx.as_deref(), Some("3"));

    assert_eq!(parse_tag(""), Err(TopoNameError::EmptyTag));
    assert_eq!(
        parse_tag("X1:extrude:top"),
        Err(TopoNameError::InvalidPrefix)
    );
    assert_eq!(
        parse_tag("Fab:extrude:top"),
        Err(TopoNameError::InvalidFeatureNumber)
    );
    assert_eq!(
        parse_tag("F1:extrude"),
        Err(TopoNameError::InvalidSegmentCount)
    );
    assert_eq!(
        parse_tag("F1:extrude:top:0:extra"),
        Err(TopoNameError::InvalidSegmentCount)
    );
    assert_eq!(parse_tag("F1::top"), Err(TopoNameError::EmptySegment));
}

#[test]
fn multi_feature_rebuild_chain_survives_composition() {
    let mut arena = TopoArena::new();
    let f1_top = arena.intern("F1:extrude:top", TopoKind::Face).unwrap();
    let f1_side = arena.intern("F1:extrude:side:0", TopoKind::Face).unwrap();
    let f1_bot = arena.intern("F1:extrude:bottom", TopoKind::Face).unwrap();
    let f2_top = arena.intern("F2:cut:top", TopoKind::Face).unwrap();
    let f2_hole = arena.intern("F2:cut:wall:0", TopoKind::Face).unwrap();
    let f3_side_a = arena.intern("F3:split:side:0", TopoKind::Face).unwrap();
    let f3_side_b = arena.intern("F3:split:side:1", TopoKind::Face).unwrap();
    let f4_top = arena.intern("F4:fillet:top", TopoKind::Face).unwrap();
    let f5_top = arena.intern("F5:chamfer:top", TopoKind::Face).unwrap();

    let mut b_cut = ShapeHistoryBuilder::new(arena.len());
    b_cut.record(f1_top, f2_top, EvolutionKind::Modified);
    b_cut.record(f2_hole, f2_hole, EvolutionKind::Generated);
    b_cut.record_deleted(f1_bot);
    let h_cut = b_cut.build();

    let mut b_split = ShapeHistoryBuilder::new(arena.len());
    b_split.record(f1_side, f3_side_a, EvolutionKind::Split);
    b_split.record(f1_side, f3_side_b, EvolutionKind::Split);
    let h_split = b_split.build();

    let mut b_fillet = ShapeHistoryBuilder::new(arena.len());
    b_fillet.record(f2_top, f4_top, EvolutionKind::Modified);
    let h_fillet = b_fillet.build();

    let mut b_chamfer = ShapeHistoryBuilder::new(arena.len());
    b_chamfer.record(f4_top, f5_top, EvolutionKind::Modified);
    let h_chamfer = b_chamfer.build();

    let composed = ShapeHistoryCsr::compose_chain(&[h_cut, h_split, h_fillet, h_chamfer]);
    assert_eq!(composed.resolve_all(f1_top), Resolution::Resolved(f5_top));
    assert_eq!(
        composed.resolve_all(f1_side),
        Resolution::SplitInto(vec![f3_side_a, f3_side_b])
    );
    assert_eq!(composed.resolve_all(f1_bot), Resolution::Deleted);

    let current_faces = vec![
        planar_face(f5_top, [0.0, 0.0, 20.0], [0.0, 0.0, 1.0], 100.0),
        planar_face(f3_side_a, [10.0, 0.0, 10.0], [1.0, 0.0, 0.0], 40.0),
        planar_face(f3_side_b, [10.0, 5.0, 10.0], [1.0, 0.0, 0.0], 35.0),
        planar_face(f2_hole, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0], 80.0),
    ];

    let top_sel = Selector::NormalAligned {
        dir: [0.0, 0.0, 1.0],
        tol_cos: 0.99,
    };
    let top_res = resolve_with_fallback(f1_top, &composed, &current_faces, &arena, &top_sel);
    assert_eq!(top_res.status, FallbackStatus::Exact);
    assert_eq!(top_res.faces, vec![f5_top]);

    let side_res = resolve_with_fallback(f1_side, &composed, &current_faces, &arena, &top_sel);
    assert_eq!(side_res.status, FallbackStatus::SplitResolved);
    assert_eq!(side_res.faces, vec![f3_side_a, f3_side_b]);

    let bot_sel = Selector::And(
        Box::new(Selector::NormalAligned {
            dir: [0.0, 0.0, -1.0],
            tol_cos: 0.99,
        }),
        Box::new(Selector::AxisExtremum {
            axis: Axis::Z,
            end: AxisEnd::Min,
        }),
    );
    let bot_res = resolve_with_fallback(f1_bot, &composed, &current_faces, &arena, &bot_sel);
    assert_eq!(bot_res.status, FallbackStatus::GeometricFallback);
    assert_eq!(bot_res.faces, vec![f2_hole]);

    let impossible = Selector::AreaRange { min: 1e6, max: 2e6 };
    let lost_res = resolve_with_fallback(f1_bot, &composed, &current_faces, &arena, &impossible);
    assert_eq!(lost_res.status, FallbackStatus::Lost);
    assert!(lost_res.faces.is_empty());
}

#[test]
fn csr_composition_is_associative_and_cycle_safe() {
    let mut ba = ShapeHistoryBuilder::new(8);
    ba.record(TopoId(0), TopoId(1), EvolutionKind::Modified);
    ba.record(TopoId(2), TopoId(3), EvolutionKind::Split);
    ba.record(TopoId(2), TopoId(4), EvolutionKind::Split);
    ba.record(TopoId(5), TopoId(6), EvolutionKind::Merged);
    ba.record_deleted(TopoId(7));
    let a = ba.build();

    let mut bb = ShapeHistoryBuilder::new(8);
    bb.record(TopoId(1), TopoId(2), EvolutionKind::Modified);
    bb.record(TopoId(3), TopoId(5), EvolutionKind::Merged);
    bb.record(TopoId(4), TopoId(5), EvolutionKind::Merged);
    bb.record_deleted(TopoId(6));
    let b = bb.build();

    let mut bc = ShapeHistoryBuilder::new(8);
    bc.record(TopoId(2), TopoId(0), EvolutionKind::Split);
    bc.record(TopoId(2), TopoId(6), EvolutionKind::Split);
    bc.record(TopoId(5), TopoId(1), EvolutionKind::Modified);
    let c = bc.build();

    let left = a.compose(&b).compose(&c);
    let right = a.compose(&b.compose(&c));
    assert_eq!(left, right);

    let mut cyc = ShapeHistoryBuilder::new(3);
    cyc.record(TopoId(0), TopoId(1), EvolutionKind::Modified);
    cyc.record(TopoId(1), TopoId(0), EvolutionKind::Modified);
    let cyclic = cyc.build();
    let res = cyclic.resolve_all(TopoId(0));
    assert!(matches!(res, Resolution::Resolved(_)));
    let compressed = cyclic.compress();
    assert!(matches!(
        compressed.resolve_all(TopoId(0)),
        Resolution::Resolved(_)
    ));
}

#[test]
fn geometric_selectors_combine_and_sort() {
    let mut arena = TopoArena::new();
    let id0 = arena.intern("F1:extrude:top", TopoKind::Face).unwrap();
    let id1 = arena.intern("F1:extrude:side:0", TopoKind::Face).unwrap();
    let id2 = arena.intern("F2:pocket:floor", TopoKind::Face).unwrap();
    let id3 = arena.intern("F2:pocket:side:0", TopoKind::Face).unwrap();
    let faces = vec![
        planar_face(id0, [0.0, 0.0, 10.0], [0.0, 0.0, 1.0], 200.0),
        planar_face(id1, [10.0, 0.0, 5.0], [1.0, 0.0, 0.0], 100.0),
        planar_face(id2, [2.0, 0.0, 6.0], [0.0, 0.0, 1.0], 50.0),
        FaceMeta {
            id: id3,
            centroid: [5.0, 0.0, 8.0],
            normal: [0.0, 1.0, 0.0],
            area: 30.0,
            is_planar: FaceForm::Curved,
        },
    ];

    let up_max = Selector::And(
        Box::new(Selector::NormalAligned {
            dir: [0.0, 0.0, 1.0],
            tol_cos: 0.95,
        }),
        Box::new(Selector::AxisExtremum {
            axis: Axis::Z,
            end: AxisEnd::Max,
        }),
    );
    assert_eq!(select_faces(&faces, &up_max, &arena), vec![id0]);

    let mid_area = Selector::AreaRange {
        min: 40.0,
        max: 120.0,
    };
    assert_eq!(select_faces(&faces, &mid_area, &arena), vec![id1, id2]);

    let f2_or_top = Selector::Or(
        Box::new(Selector::MadeByFeature(FeatureId(2))),
        Box::new(Selector::AxisExtremum {
            axis: Axis::Z,
            end: AxisEnd::Max,
        }),
    );
    assert_eq!(
        select_faces(&faces, &f2_or_top, &arena),
        vec![id2, id3, id0]
    );

    let sorted = Selector::SortByAxis {
        axis: Axis::Z,
        order: SortOrder::Desc,
    };
    assert_eq!(
        select_faces(&faces, &sorted, &arena),
        vec![id0, id3, id2, id1]
    );
}

#[test]
fn ten_thousand_face_scale_smoke() {
    let n = 10_000u32;
    let mut arena = TopoArena::with_capacity(10_000, 16);
    let mut ids = Vec::with_capacity(10_000);
    for i in 0..n {
        let sub = i.to_string();
        let id = arena
            .intern_parts(FeatureId(1), "extrude", "cell", Some(&sub), TopoKind::Face)
            .unwrap();
        ids.push(id);
    }
    let mut b1 = ShapeHistoryBuilder::with_capacity(10_000, 10_000);
    let mut b2 = ShapeHistoryBuilder::with_capacity(10_000, 10_000);
    for i in 0..n {
        let cur = TopoId(i);
        if i % 10 == 0 {
            b1.record(cur, TopoId(i), EvolutionKind::Split);
            b1.record(cur, TopoId(n + i / 10), EvolutionKind::Split);
        } else if i % 7 == 0 {
            b1.record_deleted(cur);
        } else {
            b1.record(cur, cur, EvolutionKind::Modified);
        }
        if i % 5 == 0 && i % 7 != 0 {
            b2.record(cur, TopoId((i + 1) % n), EvolutionKind::Merged);
        }
    }
    let h = b1.build().compose(&b2.build());
    let resolved = h.resolve_batch(&ids);
    assert_eq!(resolved.len(), 10_000);
    assert_eq!(resolved.get(7), Some(&Resolution::Deleted));
    assert!(matches!(resolved.get(10), Some(Resolution::SplitInto(v)) if v.len() == 2));
}
