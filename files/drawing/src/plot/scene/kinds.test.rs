use std::collections::BTreeMap;

use super::*;

fn grouped(parts: &[(&str, Option<&str>)]) -> Grouping {
    let mut grouping = Grouping::default();
    for (xid, label) in parts {
        grouping.add(xid, *label);
    }
    grouping
}

fn titles(parts: &[(&str, Option<&str>)]) -> BTreeMap<String, Vec<String>> {
    let grouping = grouped(parts);
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (xid, _) in parts {
        let slot = grouping.of[*xid];
        out.entry(grouping.group(slot).name)
            .or_default()
            .push((*xid).to_owned());
    }
    out
}

fn all(grouping: &Grouping) -> Vec<PartGroup> {
    grouping
        .ordered()
        .into_iter()
        .map(|slot| grouping.group(slot))
        .collect()
}

#[test]
fn a_reducer_reads_in_machine_order() {
    let ids = [
        "dim.a",
        "bom.row.1",
        "gear.fast",
        "shaft.I",
        "frame.border",
        "bolt.1",
    ];
    let parts: Vec<_> = ids.iter().map(|id| (*id, None)).collect();
    let groups = all(&grouped(&parts));
    let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Sheet and title block",
            "Shafts",
            "Gears and drive",
            "Fasteners and fittings",
            "Dimensions",
            "Item numbers and parts list",
        ]
    );
    let annotates: Vec<bool> = groups.iter().map(|g| g.annotates).collect();
    assert_eq!(annotates, [true, false, false, false, true, true]);
}

#[test]
fn a_numbered_part_is_named_by_its_parts_list_row_in_either_language() {
    let found = titles(&[
        ("item.1", Some("Ổ lăn 6205")),
        ("item.2", Some("Trục vào")),
        ("item.3", Some("Đai ốc M8")),
        ("item.4", Some("Bearing cap")),
        ("item.5", Some("Bu lông M8")),
        ("item.6", None),
    ]);
    assert_eq!(found["Bearings and seals"], ["item.1", "item.4"]);
    assert_eq!(found["Shafts"], ["item.2"]);
    assert_eq!(found["Fasteners and fittings"], ["item.3", "item.5"]);
    assert_eq!(found["Numbered parts"], ["item.6"]);
}

#[test]
fn english_names_take_the_last_word_and_unaccented_vietnamese_the_first() {
    let found = titles(&[
        ("item.1", Some("Shaft bearing")),
        ("item.2", Some("Gear shafts")),
        ("item.3", Some("banh rang truc vit")),
        ("item.4", Some("Centre line of the cover")),
        ("block.7", Some("bushings")),
    ]);
    assert_eq!(found["Bearings and seals"], ["item.1", "block.7"]);
    assert_eq!(found["Shafts"], ["item.2"]);
    assert_eq!(found["Gears and drive"], ["item.3"]);
    assert_eq!(found["Housing and base"], ["item.4"]);
}

#[test]
fn a_kind_the_registry_lacks_is_a_group_named_after_its_id() {
    let found = titles(&[
        ("spring.left", None),
        ("spring.right", None),
        ("cam.1", None),
        ("gear.a", None),
        ("springs.x", None),
    ]);
    assert_eq!(
        found["Spring"],
        ["spring.left", "spring.right", "springs.x"]
    );
    assert_eq!(found["Cam"], ["cam.1"]);
    assert!(!found.contains_key("Other parts"));
}

#[test]
fn a_build_with_many_kinds_keeps_the_rest_in_other_parts() {
    let ids: Vec<String> = (0..20).map(|n| format!("kind{n}x.a")).collect();
    let parts: Vec<_> = ids.iter().map(|id| (id.as_str(), None)).collect();
    let found = titles(&parts);
    assert_eq!(found.len(), 13);
    assert_eq!(found["Other parts"].len(), 8);
    assert_eq!(found["Kind0x"], ["kind0x.a"]);
    let groups = all(&grouped(&parts));
    assert_eq!(groups.first().map(|g| g.key.as_str()), Some("own:kind0x"));
    assert_eq!(groups.last().map(|g| g.key.as_str()), Some("other"));
}

#[test]
fn ink_the_lift_could_not_name_is_not_a_part() {
    let grouping = grouped(&[
        ("line.1A", None),
        ("hatch.2B", None),
        ("text.3C", Some("Note")),
        ("item.1", None),
        ("42.x", None),
    ]);
    let marks: Vec<String> = all(&grouping)
        .into_iter()
        .filter(|g| g.annotates)
        .map(|g| g.name)
        .collect();
    assert_eq!(marks, ["Notes and diagrams", "Lines and hatching"]);
    assert_eq!(grouping.of["42.x"], Slot::Other);
}

#[test]
fn tables_and_blocks_follow_their_names() {
    let found = titles(&[
        ("parts_table.1", None),
        ("block.2A", Some("*U12")),
        ("block.3B", Some("BOLT M8")),
    ]);
    assert_eq!(found["Item numbers and parts list"], ["parts_table.1"]);
    assert_eq!(found["Blocks and symbols"], ["block.2A"]);
    assert_eq!(found["Fasteners and fittings"], ["block.3B"]);
}

#[test]
fn the_scene_indexes_only_the_groups_its_parts_use() {
    let mut grouping = grouped(&[("frame.border", None), ("dim.1", None)]);
    grouping.add("shaft.1", None);
    let (groups, of) = grouping.groups_of(["shaft.1", "frame.border"]);
    let keys: Vec<&str> = groups.iter().map(|g| g.key.as_str()).collect();
    assert_eq!(keys, ["sheet", "shafts"]);
    assert_eq!(of, [1, 0]);
}
