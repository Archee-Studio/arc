use acadrust::entities::{
    BoundaryEdge, Hatch, Leader, Point, PolylineEdge, Solid, Spline, Table, Tolerance,
};
use acadrust::tables::Layer;
use acadrust::{CadDocument, EntityType, Vector2, Vector3};

use super::super::Sheet;
use super::{extents, layers, units};

#[test]
fn units_maps_all_standard_insunits_codes() {
    for (code, want) in [
        (1, "inches"),
        (2, "feet"),
        (3, "miles"),
        (4, "mm"),
        (5, "cm"),
        (6, "m"),
        (7, "km"),
        (8, "microinches"),
        (9, "mils"),
        (10, "yards"),
        (14, "dm"),
        (0, "no unit set"),
    ] {
        assert_eq!(units(code), want);
    }
}

#[test]
fn layers_surfaces_plot_freeze_lock_and_off_flags() {
    let mut doc = CadDocument::new();
    let mut defpoints = Layer::new("Defpoints");
    defpoints.is_plottable = false;
    doc.layers.add(defpoints).unwrap();
    let mut hidden = Layer::new("AUX");
    hidden.freeze();
    hidden.lock();
    hidden.turn_off();
    doc.layers.add(hidden).unwrap();
    let sheet = Sheet::new(&doc);
    let rows = layers(&sheet);
    let def = rows.iter().find(|row| row.name == "Defpoints").unwrap();
    assert!(def.shown.contains("no plot"), "{}", def.shown);
    let aux = rows.iter().find(|row| row.name == "AUX").unwrap();
    assert!(
        aux.shown.contains("frozen") && aux.shown.contains("locked") && aux.shown.contains("off"),
        "{}",
        aux.shown
    );
}

#[test]
fn extents_covers_hatch_table_leader_spline_solid_tolerance_point_and_header_flags() {
    let mut doc = CadDocument::new();
    doc.header.insertion_units = 4;
    doc.header.measurement = 1;
    doc.header.lineweight_display = true;
    doc.header.plotstyle_mode = true;
    doc.header.dimension_associativity = 2;

    doc.add_entity(EntityType::Point(Point::from_coords(-10.0, -5.0, 0.0)))
        .unwrap();
    let solid = Solid::triangle(
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(20.0, 0.0, 0.0),
        Vector3::new(0.0, 15.0, 0.0),
    );
    doc.add_entity(EntityType::Solid(solid)).unwrap();
    let leader = Leader::from_vertices(vec![
        Vector3::new(5.0, 5.0, 0.0),
        Vector3::new(40.0, 30.0, 0.0),
    ]);
    doc.add_entity(EntityType::Leader(leader)).unwrap();
    let mut spline = Spline::new();
    spline.control_points = vec![Vector3::new(0.0, 0.0, 0.0), Vector3::new(60.0, 25.0, 0.0)];
    doc.add_entity(EntityType::Spline(spline)).unwrap();
    let mut hatch = Hatch::solid();
    let mut edge = PolylineEdge {
        vertices: Vec::new(),
        is_closed: true,
    };
    edge.add_vertex(Vector2::new(-20.0, 0.0), 0.0);
    edge.add_vertex(Vector2::new(10.0, 50.0), 0.0);
    let mut path = acadrust::entities::BoundaryPath::external();
    path.add_edge(BoundaryEdge::Polyline(edge));
    hatch.add_path(path);
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    let tol = Tolerance::new_full(
        Vector3::new(80.0, 10.0, 0.0),
        "A".to_owned(),
        Vector3::new(1.0, 0.0, 0.0),
        "Standard",
    );
    doc.add_entity(EntityType::Tolerance(tol)).unwrap();
    let mut tbl = Table::new(Vector3::new(10.0, 80.0, 0.0), 2, 2);
    for col in &mut tbl.columns {
        col.width = 40.0;
    }
    for row in &mut tbl.rows {
        row.height = 10.0;
    }
    doc.add_entity(EntityType::Table(Box::new(tbl))).unwrap();

    let sheet = Sheet::new(&doc);
    let rows = extents(&sheet);
    let head = rows.iter().find(|row| row.kind == "header").unwrap();
    assert!(
        head.shown.contains("units mm")
            && head.shown.contains("metric")
            && head.shown.contains("lwdisplay on")
            && head.shown.contains("CTB")
            && head.shown.contains("dimassoc 2"),
        "{}",
        head.shown
    );
    let model = rows.iter().find(|row| row.name == "Model").unwrap();
    assert_eq!(model.low, Some([-20.0, -5.0]));
    assert_eq!(model.high, Some([90.0, 80.0]));
}
