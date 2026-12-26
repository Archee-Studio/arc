use std::f64::consts::TAU;

use arc_mesh::{
    Brep, Edge, FINE, Face, Line, Shell, Surface, brep, step, verify_step_bytes, whole,
};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use super::{
    StepError, StepFaceKind, StepSurfaceKind, clash_step_bodies, parse_step, preview_glb,
    project_silhouette_svg, to_markdown, transform_bounds,
};

fn rod(radius: f64, length: f64) -> Shape {
    Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (length, 0.0), (length, radius), (0.0, radius)]),
        sweep: TAU,
    }
}

fn drilled_block() -> Body {
    let square = [(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (-10.0, 10.0)];
    let block = Shape::Extrude {
        outline: Outline::polygon(&square),
        length: 30.0,
    };
    let drill = Pose::new(V3::new(15.0, 0.0, -20.0), V3::Z, V3::X);
    Body {
        path: "bracket".to_owned(),
        leaves: vec![
            Leaf::new("plate", block, Pose::default()),
            Leaf::new("bore", rod(4.0, 40.0), drill).hole(),
        ],
    }
}

#[test]
fn round_trips_exported_arc_solid_step() {
    let body = drilled_block();
    let skin = whole(&body, FINE).expect("skin");
    let made = brep(&skin);
    let raw = step("bracket-assy", &[("bracket".to_owned(), made)]).expect("step export");
    let lifted = parse_step(&raw).expect("step lift");

    assert_eq!(lifted.solids, vec!["bracket"]);
    assert_eq!(lifted.products, vec!["bracket"]);
    assert_eq!(lifted.faces.len(), 7);
    assert!((lifted.bounds.min[0] - 0.0).abs() < 1e-3);
    assert!((lifted.bounds.max[0] - 30.0).abs() < 1e-3);
    assert!((lifted.bounds.min[1] + 10.0).abs() < 1e-3);
    assert!((lifted.bounds.max[1] - 10.0).abs() < 1e-3);
    assert!((lifted.bounds.min[2] + 10.0).abs() < 1e-3);
    assert!((lifted.bounds.max[2] - 10.0).abs() < 1e-3);

    for p in &lifted.skin.points {
        assert!(lifted.bounds.contains_point(*p, 1e-6));
    }

    let cyl_diams: Vec<f64> = lifted
        .faces
        .iter()
        .filter_map(|f| match f.kind {
            StepFaceKind::Cylinder { diameter, .. } => Some(diameter),
            StepFaceKind::Plane { .. } => None,
        })
        .collect();
    assert_eq!(cyl_diams.len(), 1);
    assert!((cyl_diams[0] - 8.0).abs() < 1e-3);

    let glb = preview_glb(&lifted);
    assert_eq!(glb.get(..4), Some(b"glTF".as_slice()));
    assert_eq!(glb.len() % 4, 0);

    let svg = project_silhouette_svg(&lifted);
    assert!(svg.starts_with("<svg "));
    assert!(svg.ends_with("</svg>"));

    let md = to_markdown(
        &lifted,
        "bracket.step",
        "bracket-step",
        u64::try_from(raw.len()).expect("len"),
    );
    assert!(md.contains("# bracket.step"));
    assert!(md.contains("diameter `8.000 mm`"));
    assert!(md.contains("30.000 x 20.000 x 20.000 mm"));
}

#[test]
fn detects_clash_and_clears_when_shifted_or_cut() {
    let body = drilled_block();
    let made = brep(&whole(&body, FINE).expect("skin"));
    let raw = step("bracket", &[("bracket".to_owned(), made)]).expect("step");
    let lifted = parse_step(&raw).expect("lift");

    let hit = clash_step_bodies(&lifted, std::slice::from_ref(&body), 0.05);
    assert_eq!(hit.len(), 1);
    assert_eq!(hit[0].step_part, "bracket");
    assert_eq!(hit[0].body_path, "bracket");

    let shifted = Body {
        path: "spacer".to_owned(),
        leaves: vec![Leaf::new(
            "s",
            Shape::Extrude {
                outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]),
                length: 10.0,
            },
            Pose::shift(V3::new(40.0, 0.0, 0.0)),
        )],
    };
    assert!(clash_step_bodies(&lifted, &[shifted], 0.05).is_empty());

    let cut_only = Body {
        path: "hole".to_owned(),
        leaves: vec![
            Leaf::new(
                "h",
                rod(4.0, 40.0),
                Pose::new(V3::new(15.0, 0.0, -20.0), V3::Z, V3::X),
            )
            .hole(),
        ],
    };
    assert!(clash_step_bodies(&lifted, &[cut_only], 0.05).is_empty());

    let scaled = transform_bounds(lifted.bounds, 2.0, [5.0, -3.0, 1.0]);
    assert!((scaled.max[0] - 65.0).abs() < 1e-6);
    assert!((scaled.min[1] + 23.0).abs() < 1e-6);
}

#[test]
fn parses_vendor_ap203_step_with_inch_units() {
    let vendor = r#"ISO-10303-21;
HEADER;
FILE_SCHEMA(('CONFIG_CONTROL_DESIGN'));
ENDSEC;
DATA;
#1 = (LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT($,.METRE.) CONVERSION_BASED_UNIT('INCH',#2));
#3 = PRODUCT('VENDOR_PLATE','plate','',(#4));
#10 = CARTESIAN_POINT('',(0.E+00, 0.E+00, 0.E+00));
#11 = CARTESIAN_POINT('',(2.0, 1.0, 0.5));
#12 = DIRECTION('',(0.0, 0.0, 1.0));
#13 = DIRECTION('',(1.0, 0.0, 0.0));
#14 = AXIS2_PLACEMENT_3D('',#10,#12,#13);
#15 = PLANE('',#14);
#16 = VERTEX_POINT('',#10);
#17 = VERTEX_POINT('',#11);
#18 = ADVANCED_FACE('TOP_FACE',(),#15,.T.);
ENDSEC;
END-ISO-10303-21;
"#;
    let lifted = parse_step(vendor.as_bytes()).expect("vendor step");
    assert_eq!(lifted.schema, "CONFIG_CONTROL_DESIGN");
    assert!((lifted.unit_scale_mm - 25.4).abs() < 1e-9);
    assert_eq!(lifted.products, vec!["VENDOR_PLATE"]);
    assert!((lifted.bounds.max[0] - 50.8).abs() < 1e-6);
    assert!((lifted.bounds.max[1] - 25.4).abs() < 1e-6);
    assert!((lifted.bounds.max[2] - 12.7).abs() < 1e-6);
    assert_eq!(lifted.faces.len(), 1);
    assert_eq!(lifted.faces[0].name, "TOP_FACE");
}

#[test]
fn rejects_disguised_or_incomplete_step_payloads() {
    assert_eq!(parse_step(b"%PDF-1.7\n"), Err(StepError::MissingHeader));
    assert_eq!(
        parse_step(b"ISO-10303-21;\0"),
        Err(StepError::BinaryPayload)
    );
    assert_eq!(
        parse_step(b"ISO-10303-21;HEADER;ENDSEC;"),
        Err(StepError::MissingData)
    );
    assert_eq!(
        parse_step(b"ISO-10303-21;HEADER;ENDSEC;DATA;ENDSEC;END-ISO-10303-21;"),
        Err(StepError::EmptyGeometry)
    );
}

#[test]
fn parses_cone_sphere_torus_and_validates_exported_volume() {
    let p0 = V3::new(0.0, 0.0, 0.0);
    let p1 = V3::new(10.0, 0.0, 0.0);
    let mut b = Brep {
        corners: vec![p0, p1],
        edges: vec![Edge {
            points: vec![p0, p1],
            ends: (0, 1),
            line: Line::Straight,
        }],
        shells: vec![Shell {
            faces: vec![
                Face {
                    surface: Surface::Cone {
                        at: p0,
                        axis: V3::Z,
                        radius: 6.0,
                        slope: -0.0,
                    },
                    outward: true,
                    loops: vec![],
                },
                Face {
                    surface: Surface::Sphere {
                        at: V3::new(0.0, 0.0, 20.0),
                        radius: 5.0,
                    },
                    outward: true,
                    loops: vec![],
                },
                Face {
                    surface: Surface::Torus {
                        at: V3::new(0.0, 0.0, -10.0),
                        axis: V3::Z,
                        major: 8.0,
                        minor: 2.0,
                    },
                    outward: true,
                    loops: vec![],
                },
            ],
            volume: 250.25,
            low: V3::new(-10.0, -10.0, -12.0),
            high: V3::new(10.0, 10.0, 25.0),
        }],
    };
    let raw = step("turned", &[("turned".to_owned(), b.clone())]).expect("export");
    assert!(verify_step_bytes(&raw).passed);
    let text = String::from_utf8(raw.clone()).expect("utf8");
    assert!(text.contains("VOLUME_MEASURE(250.25)"));
    assert!(text.contains("DERIVED_UNIT_ELEMENT("));
    assert!(text.contains("PROPERTY_DEFINITION('validation property'"));

    let lifted = parse_step(&raw).expect("lift");
    assert_eq!(lifted.surfaces.len(), 3);
    assert!(lifted.surfaces.iter().any(|s| matches!(
        s.kind,
        StepSurfaceKind::Cone { radius, .. } if (radius - 6.0).abs() < 1e-6
    )));
    assert!(lifted.surfaces.iter().any(|s| matches!(
        s.kind,
        StepSurfaceKind::Sphere { radius } if (radius - 5.0).abs() < 1e-6
    )));
    assert!(lifted.surfaces.iter().any(|s| matches!(
        s.kind,
        StepSurfaceKind::Torus { major_radius, minor_radius, .. }
            if (major_radius - 8.0).abs() < 1e-6 && (minor_radius - 2.0).abs() < 1e-6
    )));
    assert!((lifted.bounds.max[2] - 25.0).abs() < 1e-3);
    assert!((lifted.bounds.min[2] + 12.0).abs() < 1e-3);
    assert!((lifted.bounds.max[0] - 10.0).abs() < 1e-3);
    assert!(!lifted.skin.faces.is_empty());

    let svg = project_silhouette_svg(&lifted);
    assert!(svg.contains("M "));
    let md = to_markdown(
        &lifted,
        "turned.step",
        "turned",
        u64::try_from(raw.len()).expect("len"),
    );
    assert!(md.contains("## Analytical Surfaces"));
    assert!(md.contains("(cone)"));
    assert!(md.contains("(sphere)"));
    assert!(md.contains("(torus)"));

    b.shells[0].volume = f64::NAN;
    assert!(step("bad", &[("bad".to_owned(), b)]).is_err());

    let zero_line = Brep {
        corners: vec![p0],
        edges: vec![Edge {
            points: vec![p0, p0],
            ends: (0, 0),
            line: Line::Straight,
        }],
        shells: vec![],
    };
    assert!(step("z", &[("z".to_owned(), zero_line)]).is_err());

    let bad_circle = Brep {
        corners: vec![p0],
        edges: vec![Edge {
            points: vec![p0],
            ends: (0, 0),
            line: Line::Circle {
                at: p0,
                normal: V3::Z,
                radius: -1.0,
            },
        }],
        shells: vec![],
    };
    assert!(step("c", &[("c".to_owned(), bad_circle)]).is_err());
}

#[test]
fn parses_comments_unicode_header_partial_arc_and_custom_units() {
    let raw = r#"ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('Flange \X4\00F8\X0\20 \\ test'),'2;1');
FILE_NAME('flange.step','2026-12-25T10:00:00',(''),(''),'FreeCAD 1.0','OpenCASCADE','');
file_schema(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));
ENDSEC;
DATA;
/* comment containing semicolon; should not split entity */
#1 = (LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));
#2 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(10.0),#1);
#3 = (CONVERSION_BASED_UNIT('CM',#2) LENGTH_UNIT() NAMED_UNIT(*));
#4 = (CONVERSION_BASED_UNIT('DEGREE',#99) NAMED_UNIT(*) PLANE_ANGLE_UNIT());
#10 = CARTESIAN_POINT('',(0.,0.,0.));
#11 = CARTESIAN_POINT('',(1.,0.,0.));
#12 = CARTESIAN_POINT('',(0.,1.,0.));
#13 = DIRECTION('',(0.,0.,1.));
#14 = DIRECTION('',(1.,0.,0.1));
#15 = AXIS2_PLACEMENT_3D('',#10,#13,#14);
#16 = VERTEX_POINT('',#11);
#17 = VERTEX_POINT('',#12);
#18 = CIRCLE('',#15,1.);
#19 = EDGE_CURVE('',#16,#17,#18,.T.);
#20 = ORIENTED_EDGE('',*,*,#19,.T.);
#21 = EDGE_LOOP('',(#20));
#22 = FACE_BOUND('',#21,.T.);
#23 = PLANE('',#15);
#24 = ADVANCED_FACE('ARC_TOP',(#22),#23,.T.);
#25 = CONICAL_SURFACE('',#15,2.,30.);
#26 = ADVANCED_FACE('CONE_DEG',(),#25,.T.);
ENDSEC;
END-ISO-10303-21;
"#;
    let lifted = parse_step(raw.as_bytes()).expect("parse");
    assert_eq!(
        lifted.schema,
        "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF"
    );
    assert_eq!(lifted.header.description, "Flange ø20 \\ test");
    assert_eq!(lifted.header.file_name, "flange.step");
    assert_eq!(lifted.header.timestamp, "2026-12-25T10:00:00");
    assert_eq!(lifted.header.preprocessor, "FreeCAD 1.0");
    assert_eq!(lifted.header.originating_system, "OpenCASCADE");
    assert!((lifted.unit_scale_mm - 10.0).abs() < 1e-9);

    let arc_face = lifted
        .faces
        .iter()
        .find(|f| f.name == "ARC_TOP")
        .expect("arc face");
    assert!(arc_face.points.len() > 2);
    let has_mid_arc = arc_face.points.iter().any(|p| {
        let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
        (r - 10.0).abs() < 1e-4 && p[0] > 2.0 && p[1] > 2.0
    });
    assert!(has_mid_arc);

    let cone = lifted
        .surfaces
        .iter()
        .find(|s| s.name == "CONE_DEG")
        .expect("cone");
    match &cone.kind {
        StepSurfaceKind::Cone {
            radius,
            semi_angle_rad,
            ..
        } => {
            assert!((radius - 20.0).abs() < 1e-6);
            assert!((semi_angle_rad - std::f64::consts::FRAC_PI_6).abs() < 1e-6);
        }
        other => panic!("expected cone, got {other:?}"),
    }
}

#[test]
fn parses_foot_micro_brep_with_voids_and_polyline_edges() {
    let raw = r#"ISO-10303-21;
HEADER;
FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));
ENDSEC;
DATA;
#1 = (CONVERSION_BASED_UNIT('FOOT',#99) LENGTH_UNIT() NAMED_UNIT(*));
#10 = CARTESIAN_POINT('',(0.,0.,0.));
#11 = CARTESIAN_POINT('',(1.,0.,0.));
#12 = CARTESIAN_POINT('',(1.,1.,0.));
#13 = CARTESIAN_POINT('',(0.,1.,0.));
#14 = CARTESIAN_POINT('',(0.5,0.5,0.5));
#15 = DIRECTION('',(0.,0.,1.));
#16 = DIRECTION('',(1.,0.,0.));
#17 = AXIS2_PLACEMENT_3D('',#10,#15,#16);
#18 = PLANE('',#17);
#19 = POLYLINE('',(#10,#11,#12,#13));
#20 = VERTEX_POINT('',#10);
#21 = VERTEX_POINT('',#13);
#22 = EDGE_CURVE('',#20,#21,#19,.T.);
#23 = ORIENTED_EDGE('',*,*,#22,.T.);
#24 = EDGE_LOOP('',(#23));
#25 = FACE_BOUND('',#24,.T.);
#26 = ADVANCED_FACE('OUTER',(#25),#18,.T.);
#27 = CLOSED_SHELL('',(#26));
#28 = SPHERICAL_SURFACE('',#17,0.2);
#29 = ADVANCED_FACE('VOID_CAV',(),#28,.F.);
#30 = CLOSED_SHELL('',(#29));
#31 = ORIENTED_CLOSED_SHELL('',*,#30,.T.);
#32 = BREP_WITH_VOIDS('HOLLOW',#27,(#31));
ENDSEC;
END-ISO-10303-21;
"#;
    let lifted = parse_step(raw.as_bytes()).expect("void brep");
    assert!((lifted.unit_scale_mm - 304.8).abs() < 1e-6);
    assert_eq!(lifted.solids, vec!["HOLLOW"]);
    assert!(lifted.surfaces.iter().any(|s| s.name == "VOID_CAV"));
    assert!(lifted.surfaces.iter().any(|s| s.name == "OUTER"));
    assert!((lifted.bounds.max[0] - 304.8).abs() < 1e-3);

    let micro = r#"ISO-10303-21;
HEADER;
FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));
ENDSEC;
DATA;
#1 = (LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MICRO.,.METRE.));
#2 = CARTESIAN_POINT('',(1000.,0.,0.));
ENDSEC;
END-ISO-10303-21;
"#;
    let m = parse_step(micro.as_bytes()).expect("micro");
    assert!((m.unit_scale_mm - 1e-3).abs() < 1e-12);
    assert!((m.bounds.max[0] - 1.0).abs() < 1e-9);
}

#[test]
fn ignores_block_comments_inside_data_section() {
    let step = r#"ISO-10303-21;
HEADER;
FILE_SCHEMA(('AP214_IS'));
ENDSEC;
DATA;
/* #10 = CARTESIAN_POINT('',(999.0, 999.0, 999.0)); */
#10 = CARTESIAN_POINT('',(0.0, 0.0, 0.0));
#11 = /* inline comment */ CARTESIAN_POINT('',(10.0, 5.0, 2.0));
ENDSEC;
END-ISO-10303-21;
"#;
    let lifted = parse_step(step.as_bytes()).expect("step with comments");
    assert!((lifted.bounds.max[0] - 10.0).abs() < 1e-6);
    assert!((lifted.bounds.max[1] - 5.0).abs() < 1e-6);
    assert!((lifted.bounds.max[2] - 2.0).abs() < 1e-6);
}

#[test]
fn step_lex_caps_nesting_and_rejects_non_finite_numbers() {
    let deep = format!(
        "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n#1 = THING({}{});\n#2 = CARTESIAN_POINT('',(1e400, 1.0, 2.0));\n#3 = CARTESIAN_POINT('',(1.0, 2.0, 3.0));\nENDSEC;\nEND-ISO-10303-21;\n",
        "(".repeat(256),
        ")".repeat(256)
    );
    let parsed = super::lex::parse_entities(deep.split("DATA;\n").nth(1).unwrap_or(""));
    assert!(parsed.points.get(2).is_none());
    assert!(parsed.points.get(3).is_some());
}
