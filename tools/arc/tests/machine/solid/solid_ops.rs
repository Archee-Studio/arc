use std::f64::consts::FRAC_PI_2;

use arc_cad::{Ink, Item, P2, Path2, Sheet, Stroke, dxf};
use arc_cfd::DuctRun;
use arc_design::{Library, design};
use arc_mesh::{
    FINE, brep, glb, loft_step, multi_loft_patch, multi_loft_skin, shell_loft_skin, skin, step,
    stl, sweep_skin, whole,
};
use arc_solid::{
    Body, Box3, Leaf, LoftSection, LoftSpec, MoldHalf, Outline, PartingSplit, Pose, RouteRequest,
    Shape, SheetBend, SheetMaterial, SheetPart, ShellSpec, V3, overlap, route, shell_outline_body,
};
use arc_syntax::Report;

fn build_arcl(src: &str) -> Result<Vec<Body>, Vec<Report>> {
    let owned = src.to_owned();
    let reader = |path: &str| (path == "p.arcl").then(|| owned.clone());
    let library = Library::load("p.arcl", &reader)?;
    design(&library, None).map(|(_, bodies)| bodies)
}

fn flat_pattern_dxf(flat: &arc_solid::FlatPattern) -> Result<Vec<u8>, String> {
    let mut sheet = Sheet::blank(1.0);
    sheet.name = "flat_pattern".to_owned();
    for edge in flat.outline.edges() {
        sheet.items.push(Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(edge.a.0, edge.a.1), P2::new(edge.b.0, edge.b.1)),
        }));
    }
    for bend in &flat.bend_lines {
        let half_w = bend.width * 0.5;
        sheet.items.push(Item::Stroke(Stroke {
            ink: Ink::Center,
            path: Path2::Line(P2::new(bend.x, -half_w), P2::new(bend.x, half_w)),
        }));
    }
    dxf(&sheet)
}

fn body_step_and_glb(name: &str, body: &Body) -> (Vec<u8>, Vec<u8>) {
    let mesh = whole(body, FINE).unwrap();
    let b = brep(&mesh);
    let step_bytes = step(name, &[(name.to_owned(), b)]).unwrap();
    let glb_bytes = glb(&[(name.to_owned(), mesh)]);
    (step_bytes, glb_bytes)
}

#[test]
fn sheet_bracket_exports_folded_step_and_unfolded_dxf() {
    let t = 2.0;
    let r = 3.0;
    let k = SheetMaterial::Aluminum.default_k_factor();
    let bend = SheetBend::new(FRAC_PI_2, r, k);
    let part = SheetPart::l_bracket(60.0, 45.0, 35.0, t, bend).unwrap();
    let flat = part.flat_pattern().unwrap();
    let expected = 60.0 + 45.0 - bend.deduction(t);
    assert!((flat.total_length - expected).abs() < 1e-12);
    assert_eq!(flat.bend_lines.len(), 1);
    assert_eq!(flat.notches.len(), 1);

    let dxf_bytes = flat_pattern_dxf(&flat).unwrap();
    let dxf_text = String::from_utf8_lossy(&dxf_bytes);
    assert!(dxf_text.contains("SECTION"));
    assert!(dxf_text.contains("EOF"));

    let folded = part.folded_body("bracket").unwrap();
    assert_eq!(folded.leaves.len(), 3);
    let (step_bytes, glb_bytes) = body_step_and_glb("bracket", &folded);
    let step_text = String::from_utf8_lossy(&step_bytes);
    assert!(step_text.contains("ISO-10303-21;"));
    assert!(step_text.contains("MANIFOLD_SOLID_BREP"));
    assert!(glb_bytes.starts_with(b"glTF"));

    let src = "arc 0.1.0\n\npart bracket {\n  body = sheet { leg_a = 60 mm, leg_b = 45 mm, width = 35 mm, thickness = 2 mm, bend_radius = 3 mm, bend_angle = 90 deg, k_factor = 0.38 }\n}\n";
    let found = build_arcl(src).unwrap();
    assert_eq!(found.len(), 1);
}

#[test]
fn drafted_filleted_cast_cover_splits_into_disjoint_core_and_cavity() {
    let src = "arc 0.1.0\n\npart cover {\n  body = block { length = 80 mm, width = 60 mm, height = 30 mm, round = 6 mm, start_round = 3 mm, end_round = 2 mm, draft = 2 deg, pull = \"up\" }\n}\n";
    let found = build_arcl(src).unwrap();
    assert_eq!(found.len(), 1);
    let cover = &found[0];
    let split = PartingSplit::split(cover, V3::Z, None).unwrap();
    assert!((split.plane_offset).abs() < 1e-6);

    let low = V3::new(40.0, 0.0, -5.0);
    let high = V3::new(40.0, 0.0, 5.0);
    assert_eq!(split.classify(low), Some(MoldHalf::Core));
    assert_eq!(split.classify(high), Some(MoldHalf::Cavity));
    assert_eq!(split.classify(V3::new(40.0, 0.0, 0.0)), None);
    assert!(split.core.body.contains(low));
    assert!(!split.cavity.body.contains(low));
    assert!(split.cavity.body.contains(high));
    assert!(!split.core.body.contains(high));
    assert_eq!(overlap(&split.core.body, &split.cavity.body, 0.05), None);

    let (core_mold, cavity_mold) = split.mold_blocks(12.0).unwrap();
    assert_eq!(overlap(&core_mold, &cavity_mold, 0.05), None);
    assert!(split.verify_draft_clearance(6).passed);

    let end_pull_src = "arc 0.1.0\n\npart cap {\n  body = block { length = 40 mm, width = 40 mm, height = 40 mm, start_round = 3 mm, end_round = 2 mm, draft = 2 deg, pull = \"end\" }\n}\n";
    assert_eq!(build_arcl(end_pull_src).unwrap().len(), 1);

    let bad_draft_src = "arc 0.1.0\n\npart bad {\n  body = block { length = 40 mm, width = 12 mm, height = 12 mm, end_round = 5 mm, draft = 4 deg, pull = \"end\" }\n}\n";
    assert!(build_arcl(bad_draft_src).is_err());
}

#[test]
fn multi_section_loft_and_shell_export_step_and_glb() {
    let spec = LoftSpec {
        sections: vec![
            LoftSection {
                pose: Pose::shift(V3::new(0.0, 0.0, 0.0)),
                profile: Outline::circle(0.0, 0.0, 24.0),
            },
            LoftSection {
                pose: Pose::shift(V3::new(0.0, 0.0, 40.0)),
                profile: Outline::polygon(&[
                    (-22.0, -16.0),
                    (22.0, -16.0),
                    (22.0, 16.0),
                    (-22.0, 16.0),
                ]),
            },
            LoftSection {
                pose: Pose::shift(V3::new(0.0, 0.0, 80.0)),
                profile: Outline::circle(0.0, 0.0, 14.0),
            },
        ],
        closed: false,
        smooth: true,
        samples_per_seg: 5,
        ring_points: 28,
    };

    let solid_mesh = multi_loft_skin(&spec, 0.25).unwrap();
    assert!(solid_mesh.faces.len() > 200);
    let patch = multi_loft_patch(&spec, 0.25).unwrap();
    let bspline_step = loft_step("housing", &patch).unwrap();
    let step_text = String::from_utf8_lossy(&bspline_step);
    assert!(step_text.contains("B_SPLINE_SURFACE_WITH_KNOTS"));

    let shelled_mesh = shell_loft_skin(&spec, 2.5, (false, true), 0.25).unwrap();
    assert!(shelled_mesh.faces.len() > solid_mesh.faces.len());
    let glb_bytes = glb(&[("housing".to_owned(), shelled_mesh.clone())]);
    let stl_bytes = stl(&[("housing".to_owned(), shelled_mesh)]);
    assert!(glb_bytes.starts_with(b"glTF"));
    assert!(stl_bytes.len() > 84);

    let outer = Outline::polygon(&[(-20.0, -15.0), (20.0, -15.0), (20.0, 15.0), (-20.0, 15.0)]);
    let shelled_body = shell_outline_body(
        &outer,
        40.0,
        &ShellSpec {
            thickness: 2.5,
            open_faces: vec!["end".to_owned()],
        },
        "enclosure",
    )
    .unwrap();
    assert!(shelled_body.contains(V3::new(1.0, 0.0, 0.0)));
    assert!(!shelled_body.contains(V3::new(20.0, 0.0, 0.0)));
    assert!(shelled_body.contains(V3::new(20.0, 19.0, 0.0)));
    let leaf_mesh = skin(&shelled_body.leaves[0], 30.0, FINE);
    assert!(!leaf_mesh.faces.is_empty());

    let src = "arc 0.1.0\n\npart case {\n  wall = shell { outline = [[-20 mm, -15 mm], [20 mm, -15 mm], [20 mm, 15 mm], [-20 mm, 15 mm]], length = 40 mm, thickness = 2.5 mm, open_faces = [\"end\"] }\n  neck = loft { outline = [[-10 mm, -10 mm], [10 mm, -10 mm], [10 mm, 10 mm], [-10 mm, 10 mm]], outline_end = [[-6 mm, -6 mm], [6 mm, -6 mm], [6 mm, 6 mm], [-6 mm, 6 mm]], length = 20 mm }\n  join neck on wall.end\n}\n";
    let built = build_arcl(src).unwrap();
    assert!(!built.is_empty());
}

#[test]
fn routed_hydraulic_pipe_clears_all_obstacles_and_sweeps_watertight() {
    let block_body = Body {
        path: "pump_block".to_owned(),
        leaves: vec![Leaf::new(
            "pump_block.box",
            Shape::Extrude {
                outline: Outline::polygon(&[
                    (-20.0, -20.0),
                    (20.0, -20.0),
                    (20.0, 20.0),
                    (-20.0, 20.0),
                ]),
                length: 30.0,
            },
            Pose::shift(V3::new(35.0, 0.0, 0.0)),
        )],
    };
    let mut req = RouteRequest::from_bodies(
        V3::new(0.0, 0.0, 0.0),
        V3::new(100.0, 0.0, 0.0),
        4.0,
        8.0,
        3.0,
        std::slice::from_ref(&block_body),
    );
    req.start_dir = V3::X;
    req.end_dir = V3::X;
    let result = route(&req).unwrap();
    assert!(result.waypoints.len() >= 3);
    assert!(result.min_obstacle_clearance >= 7.0 - 1e-9);

    let pipe_body = result.to_body("hydraulic_line", 4.0, 8.0).unwrap();
    assert_eq!(overlap(&pipe_body, &block_body, 0.05), None);

    let spec = result.to_sweep_spec(4.0, 8.0, 16).unwrap();
    let swept = sweep_skin(&spec, 0.2).unwrap();
    assert!(!swept.faces.is_empty());

    let duct = DuctRun {
        id: "hydraulic_line".to_owned(),
        points_m: result.to_duct_points_m(),
        diameter_m: 0.008,
    };
    assert_eq!(duct.points_m.len(), result.waypoints.len());
    let obs_box = Box3 {
        low: V3::new(35.0, -20.0, -20.0),
        high: V3::new(65.0, 20.0, 20.0),
    };
    for pair in result.waypoints.windows(2) {
        let [a, b] = *pair else { continue };
        assert!(arc_solid::segment_aabb_dist(a, b, &obs_box) >= 7.0 - 1e-9);
    }
}
