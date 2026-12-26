use acadrust::entities::{
    BoundaryEdge, BoundaryPath, BoundaryPathFlags, EntityType, Hatch, Insert, Line, PolylineEdge,
};
use acadrust::objects::{ObjectType, SortEntitiesTable};
use acadrust::tables::{BlockRecord, Layer};
use acadrust::types::Vector2;
use acadrust::{CadDocument, Handle, Vector3};
use arc_geom::sheet::{Key, Refusal, Revision};
use serde_json::{Value, json};

use crate::drawings::{read, same, written};
use crate::host::{Host, agent, batch, given, landed, person, refusal, undo};
use crate::suite::old_polyline_with;

const FORMS: [&str; 2] = ["dxf", "dwg"];

struct Scene {
    doc: CadDocument,
    lines: Vec<String>,
}

fn line(y: f64) -> EntityType {
    EntityType::Line(Line::from_points(
        Vector3::new(0.0, y, 0.0),
        Vector3::new(10.0, y, 0.0),
    ))
}

fn scene(count: u32) -> Scene {
    let mut doc = CadDocument::new();
    for name in ["A", "B"] {
        let mut layer = Layer::new(name);
        layer.handle = doc.allocate_handle();
        doc.layers.add(layer).unwrap();
    }
    let lines = (0..count)
        .map(|at| {
            let mut own = line(f64::from(at));
            "A".clone_into(&mut own.common_mut().layer);
            hex(doc.add_entity(own).unwrap())
        })
        .collect();
    Scene { doc, lines }
}

fn hex(handle: Handle) -> String {
    format!("{:X}", handle.value())
}

fn entity(name: &str) -> Key {
    Key::entity(name).unwrap()
}

fn op(kind: &str, handles: &[&str], params: Value) -> Value {
    json!([{"id": kind, "author": "user", "kind": kind, "handles": handles, "params": params}])
}

fn touched(host: &Host, revision: u64) -> Vec<Key> {
    let entries = host.log.since(Revision(revision - 1));
    let arc_geom::sheet::CatchUp::Entries(entries) = entries else {
        panic!("the log starts later");
    };
    entries[0]
        .changes
        .iter()
        .map(|own| own.key.clone())
        .collect()
}

fn clash(answer: &arc_geom::sheet::Answer<arc::SheetState>) -> bool {
    matches!(refusal(answer), Refusal::Conflict { .. })
}

#[test]
fn a_move_reads_the_lock_of_a_layer_it_never_names() {
    for ext in FORMS {
        let own = scene(2);
        let mut host = Host::new(written(&own.doc, ext), ext);
        let lock = op("layer", &[], json!({"action": "lock", "name": "a"}));
        landed(&host.send(&batch(&person("p"), "k", 0, lock)));
        let shift = op("move", &[&own.lines[0]], json!({"dx": 1, "dy": 0}));
        let answer = host.send(&batch(&agent("a"), "k", 0, shift.clone()));
        assert!(clash(&answer), "{ext}: {:?}", answer.verdict);
        let answer = host.send(&batch(&agent("a"), "k2", 1, shift));
        assert!(matches!(refusal(&answer), Refusal::Blocked { dropped, .. }
            if dropped[0].reason.contains("locked")));
    }
}

#[test]
fn a_trim_reads_the_edge_it_stops_at() {
    for ext in FORMS {
        let mut own = scene(1);
        let mut post = Line::from_points(Vector3::new(5.0, -5.0, 0.0), Vector3::new(5.0, 5.0, 0.0));
        "A".clone_into(&mut post.common.layer);
        let edge = hex(own.doc.add_entity(EntityType::Line(post)).unwrap());
        let mut host = Host::new(written(&own.doc, ext), ext);
        let shift = op("move", &[&edge], json!({"dx": 1, "dy": 0}));
        landed(&host.send(&batch(&person("p"), "k", 0, shift)));
        let trim = op(
            "replace",
            &[&own.lines[0]],
            json!({"cmd": "trim", "edges": [edge], "x": 8, "y": 0}),
        );
        assert!(clash(&host.send(&batch(&agent("a"), "k", 0, trim.clone()))));
        landed(&host.send(&batch(&agent("a"), "k2", 1, trim)));
        let answer = host.send(&undo(&person("p"), "u", 2));
        assert!(
            matches!(refusal(&answer), Refusal::NeededBy { .. }),
            "{ext}"
        );
    }
}

fn block(doc: &mut CadDocument, name: &str, xref: Option<&str>) -> (Handle, Handle) {
    let mut record = BlockRecord::new(name);
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    record.flags.is_xref = xref.is_some();
    xref.unwrap_or_default().clone_into(&mut record.xref_path);
    let (owner, begin, end) = (
        record.handle,
        record.block_entity_handle,
        record.block_end_handle,
    );
    doc.block_records.add(record).unwrap();
    let mut head = EntityType::Block(acadrust::entities::Block::new(name, Vector3::ZERO));
    let mut tail = EntityType::BlockEnd(acadrust::entities::BlockEnd::new());
    for (own, handle) in [(&mut head, begin), (&mut tail, end)] {
        own.common_mut().handle = handle;
        own.common_mut().owner_handle = owner;
    }
    doc.add_entity(head).unwrap();
    doc.add_entity(tail).unwrap();
    let mut inner = line(50.0);
    inner.common_mut().owner_handle = owner;
    "A".clone_into(&mut inner.common_mut().layer);
    let inner = doc.add_entity(inner).unwrap();
    (owner, inner)
}

#[test]
fn a_layer_rename_reports_every_entity_on_it_and_comes_back() {
    for ext in FORMS {
        let mut own = scene(2);
        let (_, inner) = block(&mut own.doc, "PART", None);
        let bytes = written(&own.doc, ext);
        let mut host = Host::new(bytes.clone(), ext);
        let rename = op(
            "layer",
            &[],
            json!({"action": "rename", "name": "A", "new_name": "C"}),
        );
        landed(&host.send(&batch(&person("p"), "k", 0, rename)));
        let keys = touched(&host, 1);
        for key in [
            Key::Entity(inner.value()),
            entity(&own.lines[0]),
            entity(&own.lines[1]),
            Key::layer("A"),
            Key::layer("C"),
        ] {
            assert!(keys.contains(&key), "{ext}: {key:?} of {keys:?}");
        }
        host.checkpoint();
        host.restart();
        landed(&host.send(&undo(&person("p"), "u", 1)));
        same(&read(&bytes, ext), &read(&host.save(), ext)).unwrap();
    }
}

#[test]
fn an_xref_detach_reports_its_inserts_and_comes_back_after_a_reload() {
    for ext in FORMS {
        let mut own = scene(2);
        let (_, inner) = block(&mut own.doc, "OTHER", Some("other.dwg"));
        let place = |doc: &mut CadDocument, x: f64| {
            let insert = Insert::new("OTHER", Vector3::new(x, 0.0, 0.0));
            hex(doc.add_entity(EntityType::Insert(insert)).unwrap())
        };
        let inserts = [place(&mut own.doc, 1.0), place(&mut own.doc, 2.0)];
        own.doc.add_entity(line(9.0)).unwrap();
        let bytes = written(&own.doc, ext);
        let mut host = Host::new(bytes.clone(), ext);
        let detach = op("xref", &[], json!({"action": "detach", "name": "other"}));
        landed(&host.send(&batch(&person("p"), "k", 0, detach)));
        let keys = touched(&host, 1);
        assert!(keys.contains(&entity(&inserts[0])) && keys.contains(&entity(&inserts[1])));
        assert!(keys.contains(&Key::block("OTHER")));
        if read(&bytes, ext).get_entity(inner).is_some() {
            assert!(keys.contains(&Key::Entity(inner.value())), "{ext}");
        }
        let shift = op("move", &[&inserts[0]], json!({"dx": 1, "dy": 0}));
        assert!(clash(&host.send(&batch(&agent("a"), "k", 0, shift))));
        host.checkpoint();
        host.restart();
        landed(&host.send(&undo(&person("p"), "u", 1)));
        same(&read(&bytes, ext), &read(&host.save(), ext)).unwrap();
    }
}

#[test]
fn deletes_undone_out_of_order_after_a_reload_keep_their_place_in_draw_order() {
    for ext in FORMS {
        let own = scene(5);
        let bytes = written(&own.doc, ext);
        let mut host = Host::new(bytes, ext);
        let people = ["p", "q", "r"].map(person);
        for (at, (who, name)) in people.iter().zip([2, 1, 3]).enumerate() {
            let base = u64::try_from(at).unwrap();
            let gone = op("delete", &[&own.lines[name]], json!({}));
            landed(&host.send(&batch(who, "d", base, gone)));
        }
        let create = op(
            "create",
            &[],
            json!({"cmd": "line", "new_handles": ["~1"],
                "items": [{"t": "L", "layer": "A", "p": [0, 70, 5, 70]}]}),
        );
        let made = given(&host.send(&batch(&person("s"), "c", 3, create)), "~1");
        host.checkpoint();
        host.restart();
        for who in &people {
            let base = host.head();
            landed(&host.send(&undo(who, "u", base)));
            host.checkpoint();
            host.restart();
        }
        let doc = read(&host.save(), ext);
        let order: Vec<String> = doc
            .model_space_entities()
            .map(|own| hex(own.common().handle))
            .collect();
        let mut want = own.lines;
        want.push(made);
        assert_eq!(order, want, "{ext}");
    }
}

#[test]
fn a_line_keeps_its_place_when_the_newer_one_after_it_was_taken_back() {
    for ext in FORMS {
        let own = scene(3);
        let mut host = Host::new(written(&own.doc, ext), ext);
        let (p, q) = (person("p"), person("q"));
        let create = op(
            "create",
            &[],
            json!({"cmd": "line", "new_handles": ["~1"],
                "items": [{"t": "L", "layer": "A", "p": [0, 70, 5, 70]}]}),
        );
        landed(&host.send(&batch(&q, "c", 0, create)));
        let gone = op("delete", &[&own.lines[2]], json!({}));
        landed(&host.send(&batch(&p, "d", 1, gone)));
        landed(&host.send(&undo(&q, "u", 2)));
        host.checkpoint();
        host.restart();
        landed(&host.send(&undo(&p, "u", 3)));
        let doc = read(&host.save(), ext);
        let order: Vec<String> = doc
            .model_space_entities()
            .map(|own| hex(own.common().handle))
            .collect();
        assert_eq!(order, own.lines, "{ext}");
    }
}

#[test]
fn a_deleted_dimension_comes_back_with_its_picture_beside_a_newer_one() {
    let size = |y: u32, name: &str| {
        op(
            "create",
            &[],
            json!({"cmd": "dimension", "new_handles": [name], "items": [
            {"t": "D", "dm": "linear", "layer": "A", "p": [0, 0, 10, 0], "at": [5, y]}]}),
        )
    };
    for ext in FORMS {
        let own = scene(2);
        let mut host = Host::new(written(&own.doc, ext), ext);
        let (p, q) = (person("p"), person("q"));
        let first = given(&host.send(&batch(&p, "1", 0, size(5, "~1"))), "~1");
        let bytes = host.save();
        landed(&host.send(&batch(&p, "2", 1, op("delete", &[&first], json!({})))));
        landed(&host.send(&batch(&q, "1", 2, size(9, "~2"))));
        host.checkpoint();
        host.restart();
        landed(&host.send(&undo(&p, "u", 3)));
        landed(&host.send(&undo(&q, "u", 4)));
        same(&read(&bytes, ext), &read(&host.save(), ext)).unwrap();
    }
}

#[test]
fn a_member_of_a_group_and_a_sort_table_comes_back_as_it_was() {
    for ext in FORMS {
        let mut own = scene(4);
        let handles: Vec<Handle> = own
            .lines
            .iter()
            .map(|name| Handle::new(u64::from_str_radix(name, 16).unwrap()))
            .collect();
        own.doc.create_group("PAIR", &handles[1..3]).unwrap();
        let space = own.doc.header.model_space_block_handle;
        let dictionary = own.doc.ensure_extension_dictionary(space);
        let mut table = SortEntitiesTable::for_block(space);
        table.handle = own.doc.allocate_handle();
        table.owner_handle = dictionary;
        table.add_entry(handles[1], handles[3]);
        table.add_entry(handles[3], handles[1]);
        let sorted = table.handle;
        if let Some(ObjectType::Dictionary(own)) = own.doc.objects.get_mut(&dictionary) {
            own.add_entry("ACAD_SORTENTS", sorted);
        }
        own.doc
            .objects
            .insert(sorted, ObjectType::SortEntitiesTable(table));
        let bytes = written(&own.doc, ext);
        let before = read(&bytes, ext);
        let member = |doc: &CadDocument| {
            let group = doc.groups().next().unwrap().entities.clone();
            let sorted = doc.objects.values().find_map(|own| match own {
                ObjectType::SortEntitiesTable(own) => Some(own.get_sort_handle(handles[1])),
                _ => None,
            });
            (group, sorted)
        };
        assert_eq!(member(&before).0, handles[1..3], "{ext}");
        assert!(matches!(member(&before).1, Some(Some(_))), "{ext}");
        let mut host = Host::new(bytes, ext);
        let gone = op("delete", &[&own.lines[1]], json!({}));
        landed(&host.send(&batch(&person("p"), "d", 0, gone)));
        host.checkpoint();
        host.restart();
        landed(&host.send(&undo(&person("p"), "u", 1)));
        let after = read(&host.save(), ext);
        assert_eq!(member(&after), member(&before), "{ext}");
        same(&before, &after).unwrap();
    }
}

#[test]
fn an_associative_hatch_stays_as_sheet_edit_leaves_it_when_its_edge_goes() {
    for ext in FORMS {
        let mut own = scene(2);
        let edge = Handle::new(u64::from_str_radix(&own.lines[0], 16).unwrap());
        let mut hatch = Hatch::solid();
        let mut path = BoundaryPath::new();
        let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 5.0]]
            .map(|[x, y]| Vector2::new(x, y))
            .to_vec();
        path.edges
            .push(BoundaryEdge::Polyline(PolylineEdge::new(corners, true)));
        path.boundary_handles.push(edge);
        hatch.add_path(path);
        hatch.is_associative = true;
        own.doc
            .add_entity(EntityType::Hatch(Box::new(hatch)))
            .unwrap();
        let bytes = written(&own.doc, ext);
        for change in [
            op("move", &[&own.lines[0]], json!({"dx": 0, "dy": 1})),
            op("delete", &[&own.lines[0]], json!({})),
        ] {
            let ops = crate::host::ops(change.clone());
            let edited = arc::sheet_edit(&bytes, ext, None, &ops).unwrap();
            let mut host = Host::new(bytes.clone(), ext);
            landed(&host.send(&batch(&person("p"), "k", 0, change)));
            same(&read(&edited.bytes, ext), &read(&host.save(), ext)).unwrap();
            assert_eq!(touched(&host, 1), [entity(&own.lines[0])]);
            host.checkpoint();
            host.restart();
            landed(&host.send(&undo(&person("p"), "u", 1)));
            same(&read(&bytes, ext), &read(&host.save(), ext)).unwrap();
        }
    }
}

#[test]
fn an_undo_that_needs_a_renamed_layer_is_refused_and_changes_nothing() {
    for ext in FORMS {
        let own = scene(2);
        let mut host = Host::new(written(&own.doc, ext), ext);
        let gone = op("delete", &[&own.lines[0]], json!({}));
        landed(&host.send(&batch(&person("p"), "d", 0, gone)));
        let rename = op(
            "layer",
            &[],
            json!({"action": "rename", "name": "A", "new_name": "C"}),
        );
        landed(&host.send(&batch(&person("q"), "r", 1, rename)));
        let answer = host.send(&undo(&person("p"), "u", 2));
        assert!(
            matches!(refusal(&answer), Refusal::CannotSave { .. }),
            "{ext}: {:?}",
            answer.verdict
        );
        assert_eq!(host.head(), 2);
    }
}

#[test]
fn a_batch_the_file_cannot_hold_is_refused_whole() {
    let (bytes, poly, line) = old_polyline_with(0, 2);
    let mut host = Host::new(bytes.clone(), "dxf");
    let shift = json!([
        {"id": "1", "author": "user", "kind": "move", "handles": [line], "params": {"dx": 1, "dy": 0}},
        {"id": "2", "author": "user", "kind": "move", "handles": [poly], "params": {"dx": 1, "dy": 0}}
    ]);
    let said = arc::sheet_edit(&bytes, "dxf", None, &crate::host::ops(shift.clone())).unwrap_err();
    let answer = host.send(&batch(&person("p"), "k", 0, shift));
    assert!(
        matches!(refusal(&answer), Refusal::CannotSave { reason } if *reason == said),
        "{:?}",
        answer.verdict
    );
    assert_eq!(host.save(), bytes);
}

#[test]
fn an_old_polyline_deleted_before_a_reload_comes_back_whole() {
    let (bytes, poly, _) = old_polyline_with(0, 2);
    let mut host = Host::new(bytes.clone(), "dxf");
    let gone = op("delete", &[&poly], json!({}));
    landed(&host.send(&batch(&person("p"), "k", 0, gone)));
    host.checkpoint();
    host.restart();
    let answer = host.send(&undo(&person("p"), "u", 1));
    landed(&answer);
    same(&read(&bytes, "dxf"), &read(&host.save(), "dxf")).unwrap();
}

#[test]
fn a_handle_is_never_given_twice_even_across_a_reload() {
    let copy = |from: &str, name: &str| {
        json!({"id": name, "author": "user", "kind": "copy", "handles": [from],
            "params": {"dx": 1, "dy": 0, "new_handles": [name]}})
    };
    let gone = |name: &str| json!({"id": "d", "author": "user", "kind": "delete", "handles": [name], "params": {}});
    for ext in FORMS {
        let own = scene(1);
        let mut host = Host::new(written(&own.doc, ext), ext);
        let p = person("p");
        let from = own.lines[0].as_str();
        let both = json!([copy(from, "~1"), gone("~1")]);
        let mut seen = vec![given(&host.send(&batch(&p, "1", 0, both)), "~1")];
        host.checkpoint();
        host.restart();
        let answer = host.send(&batch(&p, "2", 1, json!([copy(from, "~2")])));
        seen.push(given(&answer, "~2"));
        landed(&host.send(&undo(&p, "3", 2)));
        host.checkpoint();
        host.restart();
        let answer = host.send(&batch(&p, "4", 3, json!([copy(from, "~3")])));
        seen.push(given(&answer, "~3"));
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 3, "{ext}: {seen:?}");
    }
}

#[test]
fn a_hatch_is_tied_to_its_edges_again_once_every_edge_is_back() {
    for ext in FORMS {
        let mut own = scene(3);
        let mut path = BoundaryPath::new();
        path.flags = BoundaryPathFlags::from_bits(7);
        let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 2.0], [0.0, 2.0]]
            .map(|[x, y]| Vector2::new(x, y))
            .to_vec();
        path.edges
            .push(BoundaryEdge::Polyline(PolylineEdge::new(corners, true)));
        let edges = [0, 2].map(|at| Handle::new(u64::from_str_radix(&own.lines[at], 16).unwrap()));
        path.boundary_handles.extend(edges);
        let mut hatch = Hatch::solid();
        hatch.add_path(path);
        hatch.is_associative = true;
        let hatch = own
            .doc
            .add_entity(EntityType::Hatch(Box::new(hatch)))
            .unwrap();
        for edge in edges {
            let line = own.doc.get_entity_mut(edge).unwrap();
            line.common_mut().reactors.push(hatch);
        }
        let bytes = written(&own.doc, ext);
        let tied = |bytes: &[u8]| match read(bytes, ext).get_entity(hatch) {
            Some(EntityType::Hatch(own)) => own.is_associative,
            _ => panic!("the hatch is gone"),
        };
        assert!(tied(&bytes), "{ext}");
        let gone = crate::host::ops(op("delete", &[&hex(hatch)], json!({})));
        let alone = arc::sheet_edit(&bytes, ext, None, &gone).unwrap();
        assert_eq!(alone.applied, 1, "{ext}: {:?}", alone.dropped);
        let mut host = Host::new(bytes.clone(), ext);
        let people = ["p", "q", "r"].map(person);
        let last = hex(hatch);
        for (at, name) in [&own.lines[0], &own.lines[2], &last]
            .into_iter()
            .enumerate()
        {
            let gone = op("delete", &[name], json!({}));
            let base = u64::try_from(at).unwrap();
            landed(&host.send(&batch(&people[at], "d", base, gone)));
            host.checkpoint();
            host.restart();
        }
        for who in &people {
            let base = host.head();
            landed(&host.send(&undo(who, "u", base)));
            host.checkpoint();
            host.restart();
        }
        same(&read(&bytes, ext), &read(&host.save(), ext)).unwrap();
    }
}
