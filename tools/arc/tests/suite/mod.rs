use std::collections::BTreeMap;
use std::fmt::Write as _;

use acadrust::entities::{
    Arc as Bow, BoundaryEdge, BoundaryPath, BoundaryPathFlags, Circle, EntityType, Hatch, Line,
    LwPolyline, LwVertex, PolylineEdge, Text,
};
use acadrust::tables::{BlockRecord, Layer};
use acadrust::types::{Color, LineWeight, Vector2};
use acadrust::{CadDocument, DxfWriter, Vector3};
use arc_geom::sheet::ops::SheetOp;
use serde_json::{Value, json};

pub(crate) const SUITE: &str = include_str!("../../../../compiler/geom/tests/actions.json");

pub(crate) fn num(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

pub(crate) fn nums(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(num).collect()
}

fn at(flat: &[f64], index: usize) -> Vector3 {
    Vector3::new(flat[index * 2], flat[index * 2 + 1], 0.0)
}

fn drawn(item: &Value) -> EntityType {
    let p = item.get("p").map(nums).unwrap_or_default();
    match item["t"].as_str().unwrap() {
        "L" => EntityType::Line(Line::from_points(at(&p, 0), at(&p, 1))),
        "C" => EntityType::Circle(Circle::from_center_radius(at(&p, 0), num(&item["r"]))),
        "A" => {
            let a = nums(&item["a"]);
            EntityType::Arc(Bow::from_center_radius_angles(
                at(&p, 0),
                num(&item["r"]),
                a[0].to_radians(),
                a[1].to_radians(),
            ))
        }
        "P" => {
            let mut poly = LwPolyline::new();
            for [x, y] in p.as_chunks::<2>().0 {
                poly.add_vertex(LwVertex::new(Vector2::new(*x, *y)));
            }
            poly.is_closed = item.get("z").and_then(Value::as_bool).unwrap_or(false);
            EntityType::LwPolyline(poly)
        }
        "T" => {
            let mut text = Text::with_value(item["s"].as_str().unwrap(), at(&p, 0))
                .with_height(num(&item["ht"]));
            text.width_factor = 0.8;
            text.oblique_angle = 15_f64.to_radians();
            EntityType::Text(text)
        }
        "H" => {
            let name = item.get("pn").and_then(Value::as_str).unwrap_or("SOLID");
            let mut hatch = if name == "SOLID" {
                Hatch::solid()
            } else {
                let mut own = Hatch::with_pattern(acadrust::entities::HatchPattern::new(name));
                own.is_solid = false;
                own
            };
            for ring in item["ls"].as_array().unwrap() {
                let points = nums(ring)
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|[x, y]| Vector2::new(*x, *y))
                    .collect();
                let mut path = BoundaryPath::new();
                path.flags = BoundaryPathFlags::from_bits(3);
                path.edges
                    .push(BoundaryEdge::Polyline(PolylineEdge::new(points, true)));
                hatch.add_path(path);
            }
            EntityType::Hatch(Box::new(hatch))
        }
        other => panic!("the suite draws a {other}, which this fixture cannot"),
    }
}

pub(crate) fn fixture(case: &Value) -> (Vec<u8>, BTreeMap<String, String>, Vec<String>) {
    let mut doc = CadDocument::new();
    let mut names = Vec::new();
    for layer in case["layers"].as_array().unwrap() {
        let name = layer["n"].as_str().unwrap();
        let mut own = Layer::new(name);
        own.color = Color::from_index(i16::try_from(layer["c"].as_i64().unwrap()).unwrap());
        own.line_weight =
            LineWeight::from_value(i16::try_from(layer["lw"].as_i64().unwrap()).unwrap());
        layer["lt"].as_str().unwrap().clone_into(&mut own.line_type);
        own.handle = doc.allocate_handle();
        doc.layers.add(own).unwrap();
        names.push(name.to_owned());
    }
    for block in case
        .get("blocks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let mut record = BlockRecord::new(block["n"].as_str().unwrap());
        let owner = doc.allocate_handle();
        record.handle = owner;
        record.block_entity_handle = doc.allocate_handle();
        record.block_end_handle = doc.allocate_handle();
        doc.block_records.add(record).unwrap();
        for item in block["e"].as_array().unwrap() {
            let mut entity = drawn(item);
            entity.common_mut().owner_handle = owner;
            doc.add_entity(entity).unwrap();
        }
    }
    let mut handles = BTreeMap::new();
    let (sizes, items): (Vec<&Value>, Vec<&Value>) = case["items"]
        .as_array()
        .unwrap()
        .iter()
        .partition(|item| item["t"] == "D");
    for item in items {
        let mut entity = drawn(item);
        let common = entity.common_mut();
        let layer = usize::try_from(item["l"].as_u64().unwrap_or(0)).unwrap();
        names[layer].clone_into(&mut common.layer);
        if let Some(color) = item.get("c").and_then(Value::as_i64) {
            common.color = Color::from_index(i16::try_from(color).unwrap());
        }
        if let Some(line) = item.get("lt").and_then(Value::as_str) {
            line.clone_into(&mut common.linetype);
        }
        if let Some(width) = item.get("lw").and_then(Value::as_i64) {
            common.line_weight = LineWeight::from_value(i16::try_from(width).unwrap());
        }
        let handle = doc.add_entity(entity).unwrap();
        handles.insert(
            item["h"].as_str().unwrap().to_owned(),
            format!("{:X}", handle.value()),
        );
    }
    let mut bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    for item in sizes {
        let layer = usize::try_from(item["l"].as_u64().unwrap_or(0)).unwrap();
        let label = item["h"].as_str().unwrap();
        let op: SheetOp = serde_json::from_value(json!({
            "id": "fixture", "author": "user", "kind": "create", "handles": [],
            "params": {"cmd": "dimension", "new_handles": [label], "items": [{
                "t": "D", "dm": item["dm"], "p": item["p"], "at": item["at"],
                "layer": names[layer]
            }]}
        }))
        .unwrap();
        let edited = arc::sheet_edit(&bytes, "dxf", None, &[op]).unwrap();
        assert_eq!(edited.applied, 1, "{:?}", edited.dropped);
        handles.insert(label.to_owned(), edited.handle_map[label].clone());
        bytes = edited.bytes;
    }
    (bytes, handles, names)
}

pub(crate) fn real_op(case: &Value, handles: &BTreeMap<String, String>) -> SheetOp {
    let mut op = case["op"].clone();
    let swap = |list: &mut Value| {
        for name in list.as_array_mut().into_iter().flatten() {
            if let Some(real) = handles.get(name.as_str().unwrap()) {
                *name = json!(real);
            }
        }
    };
    swap(&mut op["handles"]);
    for key in ["edges", "bounds"] {
        if let Some(list) = op["params"].get_mut(key) {
            swap(list);
        }
    }
    serde_json::from_value(op).unwrap()
}

pub(crate) fn old_polyline_with(head: u16, vertex: u16) -> (Vec<u8>, String, String) {
    let mut doc = CadDocument::new();
    doc.layers.add(acadrust::tables::Layer::new("B")).unwrap();
    let mut poly = acadrust::entities::Polyline2D::new();
    for [x, y] in [[0.0, 0.0], [10.0, 0.0], [10.0, 5.0]] {
        poly.vertices
            .push(acadrust::entities::Vertex2D::new(Vector3::new(x, y, 0.0)));
    }
    let poly = doc.add_entity(EntityType::Polyline2D(poly)).unwrap();
    let line = doc
        .add_entity(EntityType::Line(Line::from_points(
            Vector3::new(0.0, 20.0, 0.0),
            Vector3::new(5.0, 20.0, 0.0),
        )))
        .unwrap();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let handle = format!("{:X}", poly.value());
    (
        old_kind(&bytes, &handle, head, vertex),
        handle,
        format!("{:X}", line.value()),
    )
}

fn old_kind(bytes: &[u8], handle: &str, head: u16, vertex: u16) -> Vec<u8> {
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let start = (0..lines.len())
        .find(|at| lines[*at].trim() == "LWPOLYLINE" && lines[at + 2].trim() == handle)
        .unwrap()
        - 1;
    let end = (start + 2..lines.len())
        .step_by(2)
        .find(|at| lines[*at].trim() == "0")
        .unwrap();
    let owner = lines[start + 5].trim();
    let points: Vec<(f64, f64)> = lines[start..end]
        .chunks(2)
        .filter(|pair| pair[0].trim() == "10")
        .zip(
            lines[start..end]
                .chunks(2)
                .filter(|pair| pair[0].trim() == "20"),
        )
        .map(|(x, y)| (x[1].trim().parse().unwrap(), y[1].trim().parse().unwrap()))
        .collect();
    let mut run = format!(
        "  0\nPOLYLINE\n  5\n{handle}\n330\n{owner}\n100\nAcDbEntity\n  8\n0\n100\nAcDb2dPolyline\n 66\n1\n 10\n0.0\n 20\n0.0\n 30\n0.0\n 70\n{head}\n"
    );
    for (at, (x, y)) in points.iter().enumerate() {
        write!(
            run,
            "  0\nVERTEX\n  5\n{:X}\n330\n{handle}\n100\nAcDbEntity\n  8\n0\n100\nAcDbVertex\n100\nAcDb2dVertex\n 10\n{x:?}\n 20\n{y:?}\n 30\n0.0\n 70\n{vertex}\n",
            0xA0 + at
        )
        .unwrap();
    }
    write!(
        run,
        "  0\nSEQEND\n  5\nAF\n330\n{handle}\n100\nAcDbEntity\n  8\n0\n"
    )
    .unwrap();
    let mut out: Vec<String> = lines[..start]
        .iter()
        .map(|line| format!("{line}\n"))
        .collect();
    out.push(run);
    out.extend(lines[end..].iter().map(|line| format!("{line}\n")));
    let mut joined = out.concat();
    let seed = joined.find("$HANDSEED").unwrap();
    let value_at = seed + joined[seed..].find("\n  5\n").unwrap() + 5;
    let value_end = value_at + joined[value_at..].find('\n').unwrap();
    joined.replace_range(value_at..value_end, "B0");
    joined.into_bytes()
}
