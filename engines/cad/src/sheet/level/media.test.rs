use arc_design::{Node, Piece, Quantity, Value};
use arc_solid::{Box3, Outline, Pose, Shape, V3};

use super::{DrawMode, MediumKind, draw_center, read};
use crate::camera::Camera;
use crate::flat::{Ink, P2, Path2};
use crate::marks::Frame;
use crate::paper::Item;
use crate::sheet::lines::Center;
use crate::sheet::order::Order;
use crate::sight::Plane;

fn box_room(name: &str, lx: f64, ly: f64, lz: f64) -> Node {
    let mut room = Node::told("room", format!("asm.{name}"), vec![]);
    room.name = name.to_owned();
    let outline = Outline::polygon(&[
        (-lx * 0.5, -ly * 0.5),
        (lx * 0.5, -ly * 0.5),
        (lx * 0.5, ly * 0.5),
        (-lx * 0.5, ly * 0.5),
    ]);
    room.poses.push(Pose::default());
    room.pieces.push(Piece {
        shape: Shape::Extrude {
            outline,
            length: lz,
        },
        pose: Pose::new(V3::default(), V3::Z, V3::X),
        cut: true,
        trims: vec![],
    });
    room
}

fn len(v: f64) -> Value {
    Value::Number(Quantity::length(v))
}

#[test]
fn deprecated_oil_alias_lowers_and_emits_order_warning() {
    let mut root = Node::told(
        "asm",
        "asm".to_owned(),
        vec![(
            "cad",
            Value::Record(vec![(
                "oil".to_owned(),
                Value::Record(vec![
                    ("of".to_owned(), Value::Text("sump".to_owned())),
                    ("high".to_owned(), len(80.0)),
                    ("low".to_owned(), len(40.0)),
                ]),
            )]),
        )],
    );
    root.nodes.push(box_room("sump", 100.0, 60.0, 120.0));
    let media = read(&root).expect("oil alias parses");
    assert_eq!(media.len(), 1);
    assert_eq!(media[0].kind, MediumKind::Oil);
    assert_eq!(media[0].mode, DrawMode::Bath);
    assert_eq!(media[0].words.len(), 2);
    assert!((media[0].words[1].0 - 40.0).abs() < 1e-6);
    let mut order = Order {
        root: &root,
        plate: None,
        notes: vec![],
        told: vec![],
        owed: vec![],
        more: None,
    };
    order.unknown();
    assert_eq!(order.notes.len(), 1);
    assert!(
        order.notes[0].0.contains("cad.oil is deprecated since 0.2")
            && order.notes[0].0.contains("cad.medium"),
        "{:?}",
        order.notes
    );
}

#[test]
fn multi_chamber_surface_bath_and_fill_render_distinct_geometry() {
    let mut root = Node::told(
        "asm",
        "asm".to_owned(),
        vec![(
            "cad",
            Value::Record(vec![(
                "medium".to_owned(),
                Value::List(vec![
                    Value::Record(vec![
                        ("of".to_owned(), Value::Text("water_tank".to_owned())),
                        ("kind".to_owned(), Value::Text("water".to_owned())),
                        ("mode".to_owned(), Value::Text("surface".to_owned())),
                        ("high".to_owned(), len(70.0)),
                    ]),
                    Value::Record(vec![
                        ("of".to_owned(), Value::Text("oil_sump".to_owned())),
                        ("kind".to_owned(), Value::Text("oil".to_owned())),
                        ("mode".to_owned(), Value::Text("bath".to_owned())),
                        ("high".to_owned(), len(60.0)),
                        ("low".to_owned(), len(30.0)),
                    ]),
                    Value::Record(vec![
                        ("of".to_owned(), Value::Text("bin".to_owned())),
                        ("kind".to_owned(), Value::Text("granular".to_owned())),
                        ("mode".to_owned(), Value::Text("fill".to_owned())),
                        ("high".to_owned(), len(90.0)),
                    ]),
                ]),
            )]),
        )],
    );
    root.nodes.push(box_room("water_tank", 100.0, 60.0, 100.0));
    root.nodes.push(box_room("oil_sump", 100.0, 60.0, 100.0));
    root.nodes.push(box_room("bin", 100.0, 60.0, 100.0));
    let media = read(&root).expect("multi chamber parses");
    assert_eq!(media.len(), 3);
    assert_eq!(media[0].kind, MediumKind::Water);
    assert_eq!(media[0].mode, DrawMode::Surface);
    assert_eq!(media[0].words.len(), 1);
    assert!(media[0].words[0].1.to_lowercase().contains("water"));
    assert_eq!(media[1].kind, MediumKind::Oil);
    assert_eq!(media[1].mode, DrawMode::Bath);
    assert_eq!(media[2].kind, MediumKind::Granular);
    assert_eq!(media[2].mode, DrawMode::Fill);

    let camera = Camera::named("front").unwrap();
    let frame = Frame {
        camera,
        scale: 0.5,
        turn: 0.0,
    };
    let mut items = Vec::new();
    draw_center(
        P2::new(0.0, 70.0),
        P2::new(100.0, 70.0),
        DrawMode::Surface,
        super::LevelInk::Thin,
        None,
        &frame,
        &mut items,
    );
    assert_eq!(items.len(), 8);
    let mut ripple_lens = Vec::new();
    for item in &items[5..] {
        let Item::Stroke(s) = item else {
            panic!("expected stroke");
        };
        assert_eq!(s.ink, Ink::Thin);
        let Path2::Line(a, b) = s.path else {
            panic!("expected line");
        };
        ripple_lens.push((b.x - a.x).abs());
    }
    assert!(ripple_lens[0] > ripple_lens[1] && ripple_lens[1] > ripple_lens[2]);
    assert!((ripple_lens[1] / ripple_lens[0] - 2.0 / 3.0).abs() < 1e-4);
    assert!((ripple_lens[2] / ripple_lens[0] - 1.0 / 3.0).abs() < 1e-4);

    let plane = Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    let granular_strokes = media[2].section_rows(&camera, &[], plane, 0.5, super::LevelInk::Thin);
    assert!(
        granular_strokes.len() > 20,
        "expected granular stipple dots"
    );
    let bath_half = media[1].section_rows(&camera, &[], plane, 0.5, super::LevelInk::Thin);
    let bath_small = media[1].section_rows(&camera, &[], plane, 0.1, super::LevelInk::Thin);
    assert!(
        bath_small.len() < bath_half.len(),
        "bath must scale to paper mm"
    );
}

#[test]
fn non_z_up_cavity_projects_along_custom_up_axis() {
    let x_up = Camera {
        right: V3::new(0.0, -1.0, 0.0),
        up: V3::X,
        toward: V3::Z,
    };
    let z_up = Camera::named("front").unwrap();
    let medium = super::Medium {
        of: "vessel".to_owned(),
        room: Box3 {
            low: V3::new(0.0, -40.0, -30.0),
            high: V3::new(120.0, 40.0, 30.0),
        },
        kind: MediumKind::Water,
        mode: DrawMode::Surface,
        up: V3::X,
        high: 80.0,
        words: vec![(80.0, "Water level".to_owned(), true)],
        views: None,
    };
    assert!(medium.lines(&z_up, &[]).is_empty());
    let lines = medium.lines(&x_up, &[]);
    assert_eq!(lines.len(), 1);
    let Center::Level { from, to, mode, .. } = &lines[0] else {
        panic!("expected level");
    };
    assert_eq!(*mode, DrawMode::Surface);
    assert!((from.x + 40.0).abs() < 1e-6 && (to.x - 40.0).abs() < 1e-6);
    assert!((from.y - 80.0).abs() < 1e-6);
}

#[test]
fn tcvn_and_gost_bath_levels_emit_hidden_ink_while_iso_din_asme_stay_thin() {
    use crate::standard::StandardId;

    assert_eq!(
        super::LevelInk::for_standard(StandardId::Tcvn),
        super::LevelInk::Hidden
    );
    assert_eq!(
        super::LevelInk::for_standard(StandardId::Gost),
        super::LevelInk::Hidden
    );
    assert_eq!(
        super::LevelInk::for_standard(StandardId::Iso),
        super::LevelInk::Thin
    );
    assert_eq!(
        super::LevelInk::for_standard(StandardId::Din),
        super::LevelInk::Thin
    );
    assert_eq!(
        super::LevelInk::for_standard(StandardId::Asme),
        super::LevelInk::Thin
    );

    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let mut tcvn_items = Vec::new();
    draw_center(
        P2::new(-50.0, 0.0),
        P2::new(50.0, 0.0),
        DrawMode::Bath,
        super::LevelInk::Hidden,
        None,
        &frame,
        &mut tcvn_items,
    );
    assert_eq!(tcvn_items.len(), 1);
    let Item::Stroke(s) = &tcvn_items[0] else {
        panic!("expected stroke");
    };
    assert_eq!(s.ink, Ink::Hidden);

    let mut iso_items = Vec::new();
    draw_center(
        P2::new(-50.0, 0.0),
        P2::new(50.0, 0.0),
        DrawMode::Bath,
        super::LevelInk::Thin,
        None,
        &frame,
        &mut iso_items,
    );
    assert_eq!(iso_items.len(), 1);
    let Item::Stroke(iso_s) = &iso_items[0] else {
        panic!("expected stroke");
    };
    assert_eq!(iso_s.ink, Ink::Thin);
}

#[test]
fn draw_center_and_lines_in_clip_strictly_to_inner_cavity() {
    use arc_solid::{Body, Leaf};

    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let free = |p: P2| p.x.abs() <= 40.0 && !(p.x >= -10.0 && p.x <= 10.0);
    let mut items = Vec::new();
    draw_center(
        P2::new(-80.0, 0.0),
        P2::new(80.0, 0.0),
        DrawMode::Bath,
        super::LevelInk::Hidden,
        Some(&free),
        &frame,
        &mut items,
    );
    assert_eq!(
        items.len(),
        2,
        "expected two cavity segments split by solid"
    );
    for item in &items {
        let Item::Stroke(s) = item else {
            panic!("expected stroke");
        };
        assert_eq!(s.ink, Ink::Hidden);
        let Path2::Line(a, b) = s.path else {
            panic!("expected line");
        };
        assert!(a.x >= -40.1 && b.x <= 40.1);
        assert!(b.x <= -9.9 || a.x >= 9.9);
    }

    let outer = Outline::polygon(&[
        (-100.0, -80.0),
        (100.0, -80.0),
        (100.0, 20.0),
        (-100.0, 20.0),
    ]);
    let cavity = Outline::polygon(&[(-80.0, -60.0), (80.0, -60.0), (80.0, 20.0), (-80.0, 20.0)]);
    let mut room = Leaf::new(
        "base.room",
        Shape::Extrude {
            outline: cavity,
            length: 80.0,
        },
        Pose::new(V3::new(0.0, 40.0, 0.0), V3::new(0.0, -1.0, 0.0), V3::X),
    );
    room.cut = true;
    let base = Body {
        path: "base".to_owned(),
        leaves: vec![
            Leaf::new(
                "base.walls",
                Shape::Extrude {
                    outline: outer,
                    length: 100.0,
                },
                Pose::new(V3::new(0.0, 50.0, 0.0), V3::new(0.0, -1.0, 0.0), V3::X),
            ),
            room,
        ],
    };
    let level = super::Medium {
        of: "room".to_owned(),
        room: Box3 {
            low: V3::new(-100.0, -50.0, -80.0),
            high: V3::new(100.0, 50.0, 20.0),
        },
        kind: MediumKind::Oil,
        mode: DrawMode::Bath,
        up: V3::Z,
        high: -20.0,
        words: vec![
            (-20.0, "High".to_owned(), true),
            (-35.0, "Low".to_owned(), false),
        ],
        views: None,
    };
    let plane = Plane {
        at: V3::default(),
        toward: frame.camera.toward,
    };
    let lines = level.lines_in(
        &frame.camera,
        &[base],
        &[],
        Some(plane),
        super::LevelInk::Hidden,
    );
    assert_eq!(lines.len(), 2);
    for c in lines {
        let Center::Level {
            from, to, style, ..
        } = c
        else {
            panic!("expected level");
        };
        assert_eq!(style, super::LevelInk::Hidden);
        assert!(
            from.x >= -80.5 && to.x <= 80.5,
            "level line protruded past cavity wall: {from:?}..{to:?}"
        );
    }
}

#[test]
fn descendant_medium_resolves_world_pose_dedups_root_override_and_renders_vi_bath() {
    let mut housing = Node::told(
        "split_housing",
        "drive.box".to_owned(),
        vec![(
            "cad",
            Value::Record(vec![(
                "medium".to_owned(),
                Value::List(vec![Value::Record(vec![
                    ("of".to_owned(), Value::Text("base.room".to_owned())),
                    ("kind".to_owned(), Value::Text("oil".to_owned())),
                    ("mode".to_owned(), Value::Text("bath".to_owned())),
                    ("high".to_owned(), len(80.0)),
                    ("low".to_owned(), len(50.0)),
                ])]),
            )]),
        )],
    );
    housing.name = "box".to_owned();
    housing.poses = vec![Pose::new(V3::new(0.0, 0.0, 20.0), V3::X, V3::Y)];
    let mut base = Node::told("base", "drive.box.base".to_owned(), vec![]);
    base.name = "base".to_owned();
    base.poses = vec![Pose::default()];
    let mut room = box_room("room", 160.0, 80.0, 120.0);
    room.path = "drive.box.base.room".to_owned();
    base.nodes.push(room);
    housing.nodes.push(base);

    let mut root = Node::told(
        "drive",
        "drive".to_owned(),
        vec![(
            "cad",
            Value::Record(vec![("language".to_owned(), Value::Text("vi".to_owned()))]),
        )],
    );
    root.name = "drive".to_owned();
    root.nodes.push(housing.clone());

    let media = read(&root).expect("descendant medium parses");
    assert_eq!(media.len(), 1);
    assert_eq!(media[0].of, "box.base.room");
    let (floor, ceil) = super::axis_span(media[0].room, V3::Z);
    assert!(
        (floor - 20.0).abs() < 1e-6 && (ceil - 140.0).abs() < 1e-6,
        "expected world-shifted cavity 20..140, got {floor}..{ceil}"
    );
    let camera = Camera::named("front").unwrap();
    let plane = Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    let lines = media[0].lines_in(&camera, &[], &[], Some(plane), super::LevelInk::Hidden);
    assert_eq!(lines.len(), 2);
    let texts: Vec<&str> = lines
        .iter()
        .filter_map(|c| match c {
            Center::Level { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("Mức dầu cao nhất")),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains("Mức dầu thấp nhất")),
        "{texts:?}"
    );
    let fills = super::FillSet::new(
        media,
        &[],
        super::LevelInk::Hidden,
        vec![super::FillJob {
            view: "section_front".to_owned(),
            camera,
            plane: Some(plane),
            pieces: Vec::new(),
        }],
    );
    let mut drawn = Vec::new();
    let frame = Frame {
        camera,
        scale: 0.5,
        turn: 0.0,
    };
    fills.draw("section_front", &frame, &mut drawn);
    assert!(drawn.iter().any(|item| matches!(item, Item::Stroke(_))));

    let mut opted_out = Node::told(
        "drive",
        "drive".to_owned(),
        vec![(
            "cad",
            Value::Record(vec![("medium".to_owned(), Value::Flag(false))]),
        )],
    );
    opted_out.name = "drive".to_owned();
    opted_out.nodes.push(housing.clone());
    assert!(read(&opted_out).expect("opt-out parses").is_empty());

    let mut overridden = Node::told(
        "drive",
        "drive".to_owned(),
        vec![(
            "cad",
            Value::Record(vec![(
                "medium".to_owned(),
                Value::List(vec![Value::Record(vec![
                    ("of".to_owned(), Value::Text("box.base.room".to_owned())),
                    ("kind".to_owned(), Value::Text("oil".to_owned())),
                    ("mode".to_owned(), Value::Text("bath".to_owned())),
                    ("high".to_owned(), len(100.0)),
                    ("low".to_owned(), len(60.0)),
                ])]),
            )]),
        )],
    );
    overridden.name = "drive".to_owned();
    overridden.nodes.push(housing);
    let media = read(&overridden).expect("root override parses");
    assert_eq!(media.len(), 1);
    assert!((media[0].high - 100.0).abs() < 1e-6);
}

#[test]
fn unrelated_breakout_does_not_erase_bath_level_lines_and_ledger_explains_reason() {
    let level = super::Medium {
        of: "room".to_owned(),
        room: Box3 {
            low: V3::new(-100.0, -50.0, -80.0),
            high: V3::new(100.0, 50.0, 20.0),
        },
        kind: MediumKind::Oil,
        mode: DrawMode::Bath,
        up: V3::Z,
        high: -20.0,
        words: vec![
            (-20.0, "High oil level".to_owned(), true),
            (-40.0, "Low oil level".to_owned(), false),
        ],
        views: None,
    };
    let camera = Camera::named("front").unwrap();
    let far_plane = Some(Plane {
        at: V3::new(0.0, 0.0, 120.0),
        toward: camera.toward,
    });
    let far_ring = vec![
        P2::new(20.0, 90.0),
        P2::new(80.0, 90.0),
        P2::new(80.0, 150.0),
        P2::new(20.0, 150.0),
    ];
    let far_piece = crate::sheet::open::Piece::with_reach(
        far_plane,
        far_ring.clone(),
        crate::flat::Box2::around(far_ring),
        camera,
        Vec::new(),
    );
    let lines = level.lines_in(&camera, &[], &[far_piece], None, super::LevelInk::Hidden);
    assert_eq!(
        lines.len(),
        2,
        "unrelated breakout must not erase bath lines"
    );
    for c in lines {
        let Center::Level { from, to, .. } = c else {
            panic!("expected level");
        };
        assert!((from.x - (-100.0)).abs() < 1.0 && (to.x - 100.0).abs() < 1.0);
    }

    let make_root = |views: &str| {
        let mut root = Node::told(
            "asm",
            "asm".to_owned(),
            vec![(
                "cad",
                Value::Record(vec![
                    (
                        "views".to_owned(),
                        Value::List(vec![Value::Text(views.to_owned())]),
                    ),
                    (
                        "medium".to_owned(),
                        Value::List(vec![Value::Record(vec![
                            ("of".to_owned(), Value::Text("room".to_owned())),
                            ("kind".to_owned(), Value::Text("oil".to_owned())),
                            ("mode".to_owned(), Value::Text("bath".to_owned())),
                            ("high".to_owned(), len(80.0)),
                            ("low".to_owned(), len(40.0)),
                        ])]),
                    ),
                ]),
            )],
        );
        root.nodes.push(box_room("room", 100.0, 60.0, 120.0));
        root
    };
    let written = crate::marks::Written::new(&make_root("front"));
    let top_gaps = crate::sheet::ledger::media(&make_root("top"), &[], &written);
    assert_eq!(top_gaps.len(), 1);
    assert!(
        top_gaps[0]
            .what
            .contains("no chosen view looks across the room"),
        "{:?}",
        top_gaps[0]
    );
    let front_gaps = crate::sheet::ledger::media(&make_root("front"), &[], &written);
    assert_eq!(front_gaps.len(), 1);
    assert!(
        front_gaps[0].what.contains("occluded or clipped"),
        "{:?}",
        front_gaps[0]
    );
}

#[test]
fn a_room_filled_to_its_top_has_no_level_line() {
    let level = super::Medium {
        of: "room".to_owned(),
        room: Box3 {
            low: V3::new(-100.0, -50.0, -80.0),
            high: V3::new(100.0, 50.0, 20.0),
        },
        kind: MediumKind::Liquid,
        mode: DrawMode::Fill,
        up: V3::Z,
        high: 20.0,
        words: vec![(20.0, "Liquid level".to_owned(), true)],
        views: None,
    };
    let camera = Camera::named("front").unwrap();
    let lines = level.lines_in(&camera, &[], &[], None, super::LevelInk::Thin);
    assert!(lines.is_empty());
    let half = super::Medium {
        high: -20.0,
        ..level
    };
    assert!(
        !half
            .lines_in(&camera, &[], &[], None, super::LevelInk::Thin)
            .is_empty()
    );
}
