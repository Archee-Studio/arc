#![cfg(test)]

use arc_design::{Design, Library, design};
use arc_solid::{Body, Curve, FeatureKind, Shape, V3};

fn built(text: &str) -> (Design, Vec<Body>) {
    let source = text.to_owned();
    let reader = |path: &str| (path == "p.arcl").then(|| source.clone());
    let library = Library::load("p.arcl", &reader).unwrap_or_else(|err| panic!("{err:?}"));
    design(&library, None).unwrap_or_else(|err| panic!("{err:?}"))
}

#[test]
fn cylinder_and_bore_start_chamfer_tag_bevel_only() {
    let text = "\
arc 0.1.0

part shaft {
  bar = cylinder { d = 20 mm, length = 40 mm, start_chamfer = 2 mm }
}
";
    let (_, bodies) = built(text);
    let leaf = &bodies[0].leaves[0];
    let edges = leaf.tagged_edges();
    assert!(edges.iter().any(|item| item.kind == FeatureKind::Chamfer));
    assert!(edges.iter().any(|item| item.kind == FeatureKind::Plain));

    let silhouettes = leaf.tagged_silhouettes(V3::Z);
    assert!(silhouettes.iter().any(|item| {
        item.kind == FeatureKind::Chamfer && matches!(item.curve, Curve::Line { .. })
    }));
    assert!(silhouettes.iter().any(|item| {
        item.kind == FeatureKind::Plain && matches!(item.curve, Curve::Line { .. })
    }));

    let bore_text = "\
arc 0.1.0

part sleeve {
  shell = tube { d = 40 mm, bore = 20 mm, length = 50 mm, start_mouth = 2 mm }
}
";
    let (_, bore_bodies) = built(bore_text);
    let bore_leaf = &bore_bodies[0].leaves[0];
    let bore_silhouettes = bore_leaf.tagged_silhouettes(V3::Z);
    let has_chamfer_bevel = bore_silhouettes.iter().any(|item| {
        item.kind == FeatureKind::Chamfer
            && matches!(item.curve, Curve::Line { a, b } if (a.x - b.x).abs() > 1.0 && (a.y.hypot(a.z) - b.y.hypot(b.z)).abs() > 1.0)
    });
    let has_plain_bore = bore_silhouettes.iter().any(|item| {
        item.kind == FeatureKind::Plain
            && matches!(item.curve, Curve::Line { a, b } if (a.x - b.x).abs() > 40.0 && (a.y.hypot(a.z) - 10.0).abs() < 1e-6)
    });
    assert!(has_chamfer_bevel);
    assert!(has_plain_bore);

    let cut_bore_text = "\
arc 0.1.0

part plate {
  base = block { length = 40 mm, width = 40 mm, height = 20 mm }
  hole = cylinder { d = 12 mm, length = 20 mm, start_chamfer = 2 mm, cut = true }
  join hole in base.top { centred = true }
}
";
    let (_, cut_bodies) = built(cut_bore_text);
    let hole_leaf = cut_bodies[0]
        .leaves
        .iter()
        .find(|leaf| leaf.cut)
        .unwrap_or_else(|| panic!("expected hole leaf"));
    let hole_silhouettes = hole_leaf.tagged_silhouettes(hole_leaf.pose.y);
    assert!(hole_silhouettes.iter().any(|item| {
        item.kind == FeatureKind::Chamfer && matches!(item.curve, Curve::Line { .. })
    }));
    assert!(hole_silhouettes.iter().any(|item| {
        item.kind == FeatureKind::Plain && matches!(item.curve, Curve::Line { .. })
    }));
}

#[test]
fn block_round_and_end_trims_emit_feature_kinds() {
    let text = "\
arc 0.1.0

part housing {
  body = block { length = 40 mm, width = 30 mm, height = 20 mm, round = 5 mm }
}
";
    let (_, bodies) = built(text);
    let leaf = &bodies[0].leaves[0];
    let edges = leaf.tagged_edges();
    assert!(
        edges
            .iter()
            .any(|item| item.kind == FeatureKind::Round && matches!(item.curve, Curve::Arc { .. }))
    );
    assert!(
        edges.iter().any(
            |item| item.kind == FeatureKind::Plain && matches!(item.curve, Curve::Line { .. })
        )
    );
    let profile = leaf.tagged_profile(V3::X);
    assert_eq!(profile.len(), 4);
    assert!(profile.iter().all(|item| item.kind == FeatureKind::Round));

    let chamfered = "\
arc 0.1.0

part cap {
  body = block { length = 40 mm, width = 30 mm, height = 20 mm, start_chamfer = 2 mm }
}
";
    let (_, chamfered_bodies) = built(chamfered);
    assert!(
        chamfered_bodies[0]
            .leaves
            .iter()
            .any(|leaf| leaf.cut && leaf.kind == FeatureKind::Chamfer)
    );

    let rounded_end = "\
arc 0.1.0

part cap {
  body = block { length = 40 mm, width = 30 mm, height = 20 mm, end_round = 2 mm }
}
";
    let (_, rounded_bodies) = built(rounded_end);
    assert!(
        rounded_bodies[0]
            .leaves
            .iter()
            .any(|leaf| leaf.cut && leaf.kind == FeatureKind::Round)
    );

    let drafted = "\
arc 0.1.0

part cast {
  body = block { length = 40 mm, width = 30 mm, height = 20 mm, draft = 2 deg }
}
";
    let (_, draft_bodies) = built(drafted);
    assert!(!draft_bodies[0].leaves[0].trims.is_empty());
    assert!(
        draft_bodies[0].leaves[0]
            .trims
            .iter()
            .all(|trim| trim.kind == FeatureKind::Draft)
    );
}

#[test]
fn fillet_and_chamfer_blends_tag_emitted_leaves() {
    let fillet_text = "\
arc 0.1.0

part post {
  base = block { length = 90 mm, width = 50 mm, height = 15 mm }
  boss = cylinder { d = 24 mm, length = 20 mm }
  join boss on base.top { centred = true }
  foot = fillet { r = 4 mm, edges = [\"boss.side base.top\"] }
}
";
    let (_, fillet_bodies) = built(fillet_text);
    let fillet_leaves: Vec<_> = fillet_bodies[0]
        .leaves
        .iter()
        .filter(|leaf| leaf.kind == FeatureKind::Fillet)
        .collect();
    assert!(!fillet_leaves.is_empty());
    assert!(
        fillet_leaves
            .iter()
            .all(|leaf| !leaf.tagged_edges().is_empty())
    );

    let chamfer_text = "\
arc 0.1.0

part post {
  base = block { length = 90 mm, width = 50 mm, height = 15 mm }
  boss = cylinder { d = 24 mm, length = 20 mm }
  join boss on base.top { centred = true }
  foot = chamfer { size = 2 mm, edges = [\"boss.side base.top\"] }
}
";
    let (_, chamfer_bodies) = built(chamfer_text);
    assert!(
        chamfer_bodies[0]
            .leaves
            .iter()
            .any(|leaf| leaf.kind == FeatureKind::Chamfer)
    );
}

#[test]
fn plain_geometry_omits_provenance_keys_in_json() {
    let text = "\
arc 0.1.0

part simple {
  body = cylinder { d = 20 mm, length = 40 mm }
}
";
    let (design, bodies) = built(text);
    let body_json = serde_json::to_value(&bodies[0].leaves[0]).unwrap_or_default();
    assert!(body_json.get("kind").is_none());
    assert!(body_json.get("edge_kinds").is_none());
    let design_json = serde_json::to_value(&design).unwrap_or_default();
    let node = &design_json["root"]["nodes"][0];
    assert!(node.get("piece_kinds").is_none());
    assert!(node.get("piece_edge_kinds").is_none());
    let piece = &node["pieces"][0];
    assert!(piece.get("kind").is_none());
    assert!(piece.get("edge_kinds").is_none());
    assert!(matches!(bodies[0].leaves[0].shape, Shape::Turn { .. }));
}
