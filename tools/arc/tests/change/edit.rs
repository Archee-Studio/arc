use std::f64::consts::{FRAC_PI_2, PI};
use std::fs;
use std::process::Command;

use acadrust::entities::{
    Arc, BoundaryEdge, BoundaryPath, Circle, Dimension, DimensionLinear, Ellipse, EllipticArcEdge,
    EntityType, Hatch, HatchPattern, Line, LwPolyline, PolylineEdge, Text,
};
use acadrust::types::Vector2;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, Handle, Vector3};

fn spot(name: &str) -> String {
    let path = crate::place::own(module_path!()).join(name);
    path.to_str().unwrap().to_owned()
}

fn at(x: f64, y: f64) -> Vector3 {
    Vector3::new(x, y, 0.0)
}

fn line(a: (f64, f64), b: (f64, f64)) -> EntityType {
    EntityType::Line(Line::from_points(at(a.0, a.1), at(b.0, b.1)))
}

fn poly(spots: &[(f64, f64)]) -> EntityType {
    let spots = spots.iter().map(|p| Vector2::new(p.0, p.1));
    EntityType::LwPolyline(LwPolyline::from_points(spots.collect()))
}

fn ring(spots: &[(f64, f64)]) -> EntityType {
    let spots = spots.iter().map(|p| Vector2::new(p.0, p.1));
    let mut own = LwPolyline::from_points(spots.collect());
    own.is_closed = true;
    EntityType::LwPolyline(own)
}

struct Sheet {
    names: Vec<String>,
    files: [String; 2],
}

fn sheet(name: &str, shapes: Vec<EntityType>) -> Sheet {
    let mut doc = CadDocument::new();
    let names = shapes.into_iter().map(|own| {
        let handle = doc.add_entity(own).unwrap();
        format!("{:X}", handle.value())
    });
    let names = names.collect();
    let files = [spot(&format!("{name}.dxf")), spot(&format!("{name}.dwg"))];
    let [dxf, dwg] = &files;
    fs::write(dxf, DxfWriter::new(&doc).write_to_vec().unwrap()).unwrap();
    fs::write(dwg, DwgWriter::write_to_vec(&doc).unwrap()).unwrap();
    Sheet { names, files }
}

fn open(path: &str) -> CadDocument {
    if path.ends_with("dwg") {
        DwgReader::from_file(path).unwrap().read().unwrap()
    } else {
        DxfReader::from_file(path).unwrap().read().unwrap()
    }
}

impl Sheet {
    fn filled(&self, body: &str) -> String {
        let names = self.names.iter().enumerate();
        names.fold(body.to_owned(), |text, (at, name)| {
            text.replace(&format!("#{at}"), &format!("\"{name}\""))
        })
    }

    fn run(&self, name: &str, file: &str, body: &str) -> (i32, String, String) {
        let edit = spot(&format!("{name}.arql"));
        let body = self.filled(body);
        fs::write(&edit, format!("arc 0.1.0\n\nchange it {{\n  {body}\n}}\n")).unwrap();
        let end = file.rsplit('.').next().unwrap();
        let out = spot(&format!("{name}_out.{end}"));
        let run = Command::new(env!("CARGO_BIN_EXE_arc"))
            .args(["render", file, "--change", &edit, "-o", &out])
            .output()
            .unwrap();
        let said = String::from_utf8([run.stdout, run.stderr].concat()).unwrap();
        (run.status.code().unwrap(), said, out)
    }

    fn both(&self, name: &str, body: &str, test: impl Fn(&CadDocument, &str)) {
        for file in &self.files {
            let (code, said, out) = self.run(name, file, body);
            assert_eq!(code, 0, "{said}");
            test(&open(&out), &said);
        }
    }

    fn get<'d>(&self, doc: &'d CadDocument, at: usize) -> &'d EntityType {
        let handle = u64::from_str_radix(&self.names[at], 16).unwrap();
        doc.get_entity(Handle::new(handle)).unwrap()
    }

    fn fresh<'d>(&self, doc: &'d CadDocument) -> Vec<&'d EntityType> {
        let known = |own: &EntityType| {
            let name = format!("{:X}", own.common().handle.value());
            self.names.contains(&name)
        };
        let all = doc.entities().filter(|own| {
            !matches!(own, EntityType::Block(_) | EntityType::BlockEnd(_))
                && own.common().owner_handle == doc.header.model_space_block_handle
        });
        all.filter(|own| !known(own)).collect()
    }
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

fn ends(own: &EntityType) -> [(f64, f64); 2] {
    match own {
        EntityType::Line(own) => [(own.start.x, own.start.y), (own.end.x, own.end.y)],
        EntityType::Arc(own) => {
            let (a, b) = (own.start_point(), own.end_point());
            [(a.x, a.y), (b.x, b.y)]
        }
        _ => panic!("{own:?}"),
    }
}

fn spans(own: &EntityType, wanted: [(f64, f64); 2]) {
    for (a, b) in ends(own).iter().zip(wanted) {
        near(a.0, b.0);
        near(a.1, b.1);
    }
}

#[test]
fn a_fence_trims_all_it_crosses_and_a_line_reaches_again() {
    let own = sheet(
        "fence",
        vec![
            line((0.0, 10.0), (100.0, 10.0)),
            line((10.0, 0.0), (10.0, 20.0)),
            line((30.0, 0.0), (40.0, 20.0)),
            line((60.0, 12.0), (80.0, 20.0)),
        ],
    );
    let fence = "for c in line\n  across [[0 mm, 15 mm], [50 mm, 15 mm]]\n  check count == 2\n  cut c { at = #0, lose = c.hit }";
    own.both("fenced", fence, |doc, said| {
        spans(own.get(doc, 1), [(10.0, 0.0), (10.0, 10.0)]);
        spans(own.get(doc, 2), [(30.0, 0.0), (35.0, 10.0)]);
        assert!(said.contains("changed 2 lines"), "{said}");
    });
    let body = "for c in line\n  where c.handle == #3\n  extend c { to = #0 }";
    own.both("reached", body, |doc, _| {
        spans(own.get(doc, 3), [(55.0, 10.0), (80.0, 20.0)]);
    });
    let body = "for c in line\n  touching [[58 mm, 18 mm], [66 mm, 25 mm]]\n  delete c";
    let (code, said, _) = own.run("missed", &own.files[0], body);
    assert!(code == 2 && said.contains("finds nothing"), "{said}");
}

#[test]
fn every_curve_is_cut_at_crossings_places_and_lengths() {
    let own = sheet(
        "cuts",
        vec![
            EntityType::Circle(Circle::from_center_radius(at(0.0, 0.0), 5.0)),
            line((-9.0, 3.0), (9.0, 3.0)),
            EntityType::Ellipse(Ellipse::from_center_axes(at(0.0, 0.0), at(10.0, 0.0), 0.6)),
            poly(&[(20.0, 0.0), (30.0, 0.0), (30.0, 10.0)]),
            EntityType::Arc(Arc::from_center_radius_angles(at(50.0, 0.0), 5.0, 0.0, PI)),
        ],
    );
    let pick =
        |at: usize, act: &str| format!("for c in entity\n  where c.handle == #{at}\n  {act}");
    let body = pick(0, "cut c { at = #1, lose = [0 mm, 5 mm] }");
    own.both("ring", &body, |doc, _| {
        spans(own.get(doc, 0), [(-4.0, 3.0), (4.0, 3.0)]);
    });
    let body = pick(2, "cut c { at = #1, keep = [0 mm, 6 mm] }");
    own.both("oval", &body, |doc, _| {
        let EntityType::Ellipse(one) = own.get(doc, 2) else {
            panic!()
        };
        let x = 10.0 * one.start_parameter.cos();
        near(x, 10.0 * 0.75f64.sqrt());
        near(one.end_parameter - one.start_parameter, PI * 2.0 / 3.0);
    });
    let body = pick(3, "cut c { along = 15 mm, gap = 4 mm }");
    own.both("bent", &body, |doc, _| {
        let rest = own.fresh(doc);
        let (EntityType::LwPolyline(a), [EntityType::LwPolyline(b)]) =
            (own.get(doc, 3), rest.as_slice())
        else {
            panic!("{rest:?}")
        };
        near(a.vertices.last().unwrap().location.y, 3.0);
        near(b.vertices.first().unwrap().location.y, 7.0);
    });
    let body = pick(4, "cut c { at = [50 mm, 5 mm] }");
    own.both("halves", &body, |doc, _| {
        spans(own.get(doc, 4), [(55.0, 0.0), (50.0, 5.0)]);
        spans(own.fresh(doc)[0], [(50.0, 5.0), (45.0, 0.0)]);
    });
}

#[test]
fn corners_are_rounded_cut_sharpened_and_closed() {
    let own = sheet(
        "corners",
        vec![
            line((0.0, 0.0), (40.0, 0.0)),
            line((0.0, 0.0), (0.0, 30.0)),
            line((0.0, 10.0), (40.0, 10.0)),
            ring(&[(100.0, 0.0), (140.0, 0.0), (140.0, 20.0), (100.0, 20.0)]),
            EntityType::Arc(Arc::from_center_radius_angles(at(70.0, 0.0), 10.0, 0.0, PI)),
            line((70.0, 0.0), (95.0, 0.0)),
        ],
    );
    let pick =
        |at: usize, act: &str| format!("for c in entity\n  where c.handle == #{at}\n  {act}");
    let body = pick(0, "corner c { with = #1, round = 5 mm }");
    own.both("rounded", &body, |doc, said| {
        assert!(said.contains("changed 2 lines"), "{said}");
        spans(own.get(doc, 0), [(5.0, 0.0), (40.0, 0.0)]);
        spans(own.get(doc, 1), [(0.0, 5.0), (0.0, 30.0)]);
        let EntityType::Arc(arc) = own.fresh(doc)[0] else {
            panic!()
        };
        near(arc.radius, 5.0);
        near(arc.sweep_angle(), FRAC_PI_2);
        near(arc.center.x, 5.0);
    });
    let body = pick(0, "corner c { with = #1, chamfer = [6 mm, 30 deg] }");
    own.both("slanted", &body, |doc, _| {
        spans(own.get(doc, 0), [(6.0, 0.0), (40.0, 0.0)]);
        spans(own.get(doc, 1), [(0.0, 6.0 / 3.0f64.sqrt()), (0.0, 30.0)]);
    });
    let body = pick(
        0,
        "corner c { with = #2, at = [40 mm, 5 mm], round = 1 mm }",
    );
    own.both("closed", &body, |doc, _| {
        let EntityType::Arc(arc) = own.fresh(doc)[0] else {
            panic!()
        };
        near(arc.radius, 5.0);
        near(arc.midpoint().x, 45.0);
    });
    let body = pick(3, "corner c { round = 4 mm }");
    own.both("plate", &body, |doc, _| {
        let EntityType::LwPolyline(own) = own.get(doc, 3) else {
            panic!()
        };
        assert!(own.is_closed && own.vertices.len() == 8);
        let arcs = own.vertices.iter().filter(|one| one.bulge > 0.0);
        assert!(arcs.clone().count() == 4);
        arcs.for_each(|one| near(one.bulge, (PI / 8.0).tan()));
    });
    let body = pick(
        4,
        "corner c { with = #5, keep = [85 mm, 5 mm], round = 2 mm }",
    );
    own.both("arc", &body, |doc, _| {
        let EntityType::Arc(arc) = own.fresh(doc)[0] else {
            panic!()
        };
        near(arc.center.y, 2.0);
        near((arc.center.x - 70.0).hypot(arc.center.y), 12.0);
    });
    for (at, act, wanted) in [
        (
            0,
            "corner c { with = #1, round = 35 mm }",
            "up to 30 mm does",
        ),
        (0, "corner c { with = #2, chamfer = 2 mm }", "never meet"),
        (3, "corner c { round = 12 mm }", "up to 10 mm does"),
        (0, "corner c { round = 2 mm }", "give `with`"),
        (2, "cut c { at = #0 }", "does not cross"),
        (2, "extend c { to = #0 }", "never reaches"),
        (3, "extend c { to = #0 }", "no end to extend"),
    ] {
        let (code, said, _) = own.run("refused_corner", &own.files[0], &pick(at, act));
        assert!(code == 2 && said.contains(wanted), "{wanted}: {said}");
    }
}

#[test]
fn mirrored_and_parallel_copies_keep_their_kind() {
    let mut words = Text::with_value("abc", at(10.0, 5.0));
    words.height = 3.0;
    let mut fill = Hatch::with_pattern(HatchPattern::solid());
    let mut edge = BoundaryPath::external();
    edge.add_edge(BoundaryEdge::EllipticArc(EllipticArcEdge {
        center: Vector2::new(40.0, 0.0),
        major_axis_endpoint: Vector2::new(0.0, 3.0),
        minor_axis_ratio: 0.5,
        start_angle: FRAC_PI_2 * 3.0,
        end_angle: PI * 2.0,
        counter_clockwise: true,
    }));
    fill.add_path(edge);
    let own = sheet(
        "copies",
        vec![
            EntityType::Hatch(Box::new(fill)),
            EntityType::Text(words),
            EntityType::Arc(Arc::from_center_radius_angles(
                at(20.0, 0.0),
                5.0,
                0.0,
                FRAC_PI_2,
            )),
            ring(&[(0.0, 0.0), (30.0, 0.0), (30.0, 20.0), (0.0, 20.0)]),
        ],
    );
    let body = "for c in entity\n  copy c { mirror = [[0 mm, 0 mm], [0 mm, 9 mm]] }";
    own.both("mirrored", body, |doc, _| {
        let rest = own.fresh(doc);
        let (EntityType::Hatch(fill), EntityType::Text(words), arc) = (rest[0], rest[1], rest[2])
        else {
            panic!()
        };
        let BoundaryEdge::EllipticArc(oval) = &fill.paths[0].edges[0] else {
            panic!()
        };
        assert!(!oval.counter_clockwise);
        near(oval.start_angle, FRAC_PI_2 * 3.0);
        assert_eq!(words.generation_flags, 0);
        near(words.rotation.sin(), 0.0);
        assert!(words.rotation.cos() > 0.0);
        spans(arc, [(-20.0, 5.0), (-25.0, 0.0)]);
    });
    let body = "for c in polyline\n  copy c { offset = 2 mm, toward = [15 mm, 10 mm], count = 2 }";
    own.both("inward", body, |doc, _| {
        let rest = own.fresh(doc);
        let wide = |own: &EntityType| match own {
            EntityType::LwPolyline(own) => {
                let xs = own.vertices.iter().map(|one| one.location.x);
                xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min)
            }
            _ => panic!(),
        };
        near(wide(rest[0]), 26.0);
        near(wide(rest[1]), 22.0);
    });
    let body = "for c in polyline\n  copy c { offset = 11 mm, toward = [15 mm, 10 mm] }";
    let (code, said, _) = own.run("inner", &own.files[0], body);
    assert!(code == 2 && said.contains("up to 9.99"), "{said}");
}

#[test]
fn stretching_takes_sizes_and_hatches_along() {
    let plate = [(0.0, 0.0), (50.0, 0.0), (50.0, 20.0), (0.0, 20.0)];
    let mut fill = Hatch::with_pattern(HatchPattern::solid());
    let mut edge = BoundaryPath::external();
    let spots = plate.iter().map(|p| Vector2::new(p.0, p.1)).collect();
    edge.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(spots, true)));
    fill.add_path(edge);
    let mut size = DimensionLinear::horizontal(at(0.0, 0.0), at(50.0, 0.0));
    size.definition_point = at(50.0, -10.0);
    let own = sheet(
        "stretch",
        vec![
            ring(&plate),
            EntityType::Hatch(Box::new(fill)),
            EntityType::Dimension(Box::new(Dimension::Linear(size))),
            EntityType::Circle(Circle::from_center_radius(at(10.0, 10.0), 3.0)),
        ],
    );
    let body = "for e in entity\n  touching [[40 mm, -20 mm], [60 mm, 30 mm]]\n  stretch e { by = [15 mm, 0 mm] }";
    own.both("stretched", body, |doc, said| {
        let EntityType::LwPolyline(plate) = own.get(doc, 0) else {
            panic!()
        };
        near(plate.vertices[1].location.x, 65.0);
        near(plate.vertices[0].location.x, 0.0);
        let EntityType::Hatch(fill) = own.get(doc, 1) else {
            panic!()
        };
        let BoundaryEdge::Polyline(edge) = &fill.paths[0].edges[0] else {
            panic!()
        };
        near(edge.vertices[2].x, 65.0);
        let EntityType::Dimension(size) = own.get(doc, 2) else {
            panic!()
        };
        near(size.measurement(), 65.0);
        assert!(!said.contains("did not follow"), "{said}");
    });
    let alone = "for e in polyline\n  touching [[40 mm, -20 mm], [60 mm, 30 mm]]\n  stretch e { by = [15 mm, 0 mm] }";
    let (code, said, _) = own.run("alone", &own.files[0], alone);
    assert!(code == 0 && said.contains("to = [65 mm, 0 mm]"), "{said}");
}

type Way = fn(f64) -> (f64, f64, (f64, f64));

fn pair(at: (f64, f64)) -> String {
    format!("[{} mm, {} mm]", at.0, at.1)
}

#[test]
fn a_stepped_block_gets_its_side_view_from_the_other_two() {
    let edges = [
        [(0.0, 0.0, 0.0), (0.0, 25.0, 0.0)],
        [(60.0, 25.0, 0.0), (60.0, 25.0, 15.0)],
        [(60.0, 25.0, 15.0), (60.0, 10.0, 15.0)],
        [(30.0, 10.0, 15.0), (30.0, 10.0, 40.0)],
        [(30.0, 10.0, 40.0), (30.0, 0.0, 40.0)],
    ];
    let first: Way = |out| (-20.0 - out, 80.0 + out, (80.0, -20.0));
    let third: Way = |out| (85.0 - out, 105.0 - out, (80.0, 60.0));
    let left: Way = |out| (-20.0 - out, -20.0 - out, (-20.0, -20.0));
    for (name, way) in [("first", first), ("third", third), ("left", left)] {
        let (_, _, corner) = way(0.0);
        let slope: f64 = if (corner.0 > 0.0) == (corner.1 > 0.0) {
            1.0
        } else {
            -1.0
        };
        let mut shapes = vec![
            line((0.0, 0.0), (60.0, 0.0)),
            line(
                (corner.0 - 50.0, slope.mul_add(-50.0, corner.1)),
                (corner.0 + 50.0, slope.mul_add(50.0, corner.1)),
            ),
        ];
        for [a, b] in edges {
            shapes.push(line((a.0, way(a.1).0), (b.0, way(b.1).0)));
        }
        let own = sheet(&format!("block_{name}"), shapes);
        let known = format!("[{}, {}]", pair((0.0, way(5.0).0)), pair((way(5.0).1, 0.0)));
        for (form, mitre) in [pair(corner), "#1".to_owned(), known].iter().enumerate() {
            let place = |at: (f64, f64, f64)| {
                let (front, top) = (pair((at.0, at.2)), pair((at.0, way(at.1).0)));
                format!("{{ front = {front}, top = {top}, mitre = {mitre} }}")
            };
            let back = |at: (f64, f64, f64)| {
                let (front, side) = (pair((at.0, at.2)), pair((way(at.1).1, at.2)));
                format!("{{ front = {front}, side = {side}, mitre = {mitre} }}")
            };
            let adds = edges.map(|[a, b]| {
                let (from, to, at) = (place(a), place(b), back(a));
                format!(
                    "add line {{ from = {from}, to = {to} }}
  add circle {{ at = {at}, d = 1 mm }}
  "
                )
            });
            let adds = adds.concat();
            own.both(&format!("side_{name}_{form}"), &adds, |doc, _| {
                let rest = own.fresh(doc);
                assert_eq!(rest.len(), 2 * edges.len());
                for (pair, [a, b]) in rest.chunks(2).zip(edges) {
                    spans(pair[0], [(way(a.1).1, a.2), (way(b.1).1, b.2)]);
                    let EntityType::Circle(top) = pair[1] else {
                        panic!()
                    };
                    near(top.center.x, a.0);
                    near(top.center.y, way(a.1).0);
                }
            });
        }
    }
}

#[test]
fn endless_lines_do_not_print_and_places_come_from_the_drawing() {
    let own = sheet(
        "endless",
        vec![
            line((0.0, 0.0), (40.0, 0.0)),
            line((0.0, 10.0), (0.0, 30.0)),
            EntityType::Circle(Circle::from_center_radius(at(20.0, 0.0), 5.0)),
        ],
    );
    let body = "add xline { between = [#0, #1] }\n  add xline { along = #0, offset = 7 mm, toward = [0 mm, 9 mm] }\n  add ray { from = { cross = [#0, #1] }, to = { end = #1, near = [0 mm, 40 mm] } }\n  add circle { at = { x = { middle = #0 }, y = { middle = #1 } }, d = 2 mm }";
    own.both("helpers", body, |doc, said| {
        let rest = own.fresh(doc);
        let (EntityType::XLine(half), EntityType::XLine(beside), EntityType::Ray(up)) =
            (rest[0], rest[1], rest[2])
        else {
            panic!("{rest:?}")
        };
        near(half.direction.x, half.direction.y);
        near(half.base_point.length(), 0.0);
        near(beside.base_point.y, 7.0);
        near(up.base_point.length(), 0.0);
        near(up.direction.y, 1.0);
        let EntityType::Circle(middle) = rest[3] else {
            panic!()
        };
        near(middle.center.x, 20.0);
        near(middle.center.y, 20.0);
        let layer = doc.layers.get(&half.common.layer).unwrap();
        assert!(!layer.is_plottable && layer.name == up.common.layer);
        assert!(said.contains("does not print"), "{said}");
    });
    for (body, wanted) in [
        (
            "add circle { at = { cross = [#0, #2] }, d = 1 mm }",
            "say which with `near`",
        ),
        (
            "add circle { at = { cros = [#0, #1] }, d = 1 mm }",
            "has no `cros`",
        ),
        (
            "add circle { at = { front = [0 mm, 0 mm], top = [0 mm, -9 mm], mitre = #0 }, d = 1 mm }",
            "45 deg",
        ),
        ("add xline { angle = 5 deg }", "needs `at` and `angle`"),
    ] {
        let (code, said, _) = own.run("no_place", &own.files[0], body);
        assert!(code == 2 && said.contains(wanted), "{wanted}: {said}");
    }
    let body = "for x in line\n  where x.handle == #0\n  cut x { at = { centre = #2 }, lose = [40 mm, 0 mm] }";
    own.both("at_centre", body, |doc, _| {
        spans(own.get(doc, 0), [(0.0, 0.0), (20.0, 0.0)]);
    });
}
