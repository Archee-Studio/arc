use arc_design::{Library, design};
use arc_dfm::{Finding, Process, Shop, judge};

const BRACKET: &str = include_str!("fixtures/bracket.arcl");
const TUBE: &str = include_str!("fixtures/thin_tube.arcl");

fn shop(process: Process, material: &str, radius: f64, ratio: f64) -> Shop {
    Shop {
        process: Some(process),
        material: Some(material.to_owned()),
        tool_radius: Some(radius),
        depth_ratio: Some(ratio),
        ..Shop::default()
    }
}

#[expect(clippy::unwrap_used, reason = "test fixture helper")]
fn judged(name: &str, text: &str, shop: &Shop) -> Vec<Finding> {
    let library = Library::load(name, &|_| Some(text.to_owned())).unwrap();
    let (design, _) = design(&library, None).unwrap();
    judge(&design.root, shop).unwrap().findings
}

#[test]
fn a_sheet_shop_runs_every_rule() {
    let shop = shop(Process::SheetMetal, "mild_steel", 2.0, 10.0);
    let found = judged("bracket.arcl", BRACKET, &shop);
    let rules: Vec<&str> = found.iter().map(|finding| finding.rule.id()).collect();
    assert_eq!(rules, ["min_wall", "min_inside_radius", "bend_radius"]);
    assert!(found.iter().all(Finding::passed));
}

#[test]
fn a_moulding_shop_fails_the_wall_without_draft() {
    let shop = shop(Process::InjectionMoulding, "abs", 0.5, 4.0);
    let found = judged("bracket.arcl", BRACKET, &shop);
    let draft = found
        .iter()
        .find(|finding| finding.rule.id() == "draft")
        .unwrap();
    assert!(!draft.passed());
    assert_eq!(draft.limit.value(), 0.5);
}

#[test]
fn a_thin_wall_fails_against_its_row() {
    let shop = shop(Process::CncMilling, "aluminium_6061", 0.5, 3.0);
    let found = judged("thin_tube.arcl", TUBE, &shop);
    let wall = found
        .iter()
        .find(|finding| finding.rule.id() == "min_wall")
        .unwrap();
    assert!(!wall.passed());
    assert_eq!(wall.measured, 0.5);
    assert_eq!(wall.limit.value(), 0.8);
    assert_eq!(wall.unit.symbol(), "mm");
}

#[test]
fn u_slot_air_gap_is_not_measured_as_solid_wall() {
    let profile = [
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 30.0],
        [21.0, 30.0],
        [21.0, 10.0],
        [19.0, 10.0],
        [19.0, 30.0],
        [0.0, 30.0],
    ];
    let (thickness, _, _) = arc_dfm::geometry::thinnest_wall(&profile).unwrap();
    assert!(
        (thickness - 10.0).abs() < 1e-9,
        "expected 10 mm solid floor, got {thickness}"
    );
}

#[test]
fn extrude_section_does_not_fabricate_revolve_undercuts() {
    let part = arc_dfm::geometry::ArcPart {
        name: "plate".to_owned(),
        kind: "plate".to_owned(),
        sections: vec![arc_dfm::geometry::Section::Extrude {
            depth: 5.0,
            z_start: 0.0,
            profile: vec![
                [0.0, 0.0],
                [10.0, 0.0],
                [10.0, 20.0],
                [20.0, 20.0],
                [20.0, 5.0],
                [30.0, 5.0],
                [30.0, 20.0],
                [40.0, 20.0],
                [40.0, 0.0],
                [50.0, 0.0],
                [50.0, 30.0],
                [0.0, 30.0],
            ],
        }],
        features: Vec::new(),
    };
    let built = part.to_part();
    assert!(built.undercut_faces.is_empty());
    assert!(built.draft_faces.iter().all(|f| f.angle_deg == 0.0));
}
