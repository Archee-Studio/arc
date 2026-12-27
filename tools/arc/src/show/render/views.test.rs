use arc_design::{Library, design};
use arc_dossier::figure::{Kind, common, handed};

use super::views;

const RIG: &str = "arc 0.1.0

use std/casing
use std/gearbox

part rig {
  size = casing_size { first = { at = 0 mm, outside = 90 mm, room = 80 mm }, second = { at = 160 mm, outside = 110 mm, room = 130 mm }, inside = 120 mm }
  box = split_housing { size = size }
}
";

#[test]
fn a_cast_part_is_cut_and_common_parts_get_no_picture() {
    let library = Library::load("rig.arcl", &|_| Some(RIG.to_owned())).unwrap();
    let (design, _) = design(&library, None).unwrap();
    let views = views(&design);
    let size = |name: &str| {
        let fact = design.root.find("size").unwrap().fact(name).unwrap();
        fact.number().unwrap().base
    };
    for name in ["base", "lid"] {
        let found = handed(&design, &views, &format!("rig.box.{name}"));
        let [section] = found.as_slice() else {
            panic!("{name}: {found:?}");
        };
        assert_eq!(section.kind, Kind::Section);
        assert!(
            section
                .drawing
                .svg()
                .contains(&format!(">{}<", size("wall")))
        );
    }
    let base = handed(&design, &views, "rig.box.base")
        .remove(0)
        .drawing
        .svg();
    assert!(base.contains(&format!(">{}<", size("flange"))));
    assert!(base.contains(&format!(">t = {}<", size("wall"))));
    let common = common(&design);
    assert!(
        common.iter().any(|path| path == "rig.box.vent"),
        "{common:?}"
    );
    assert!(
        common
            .iter()
            .all(|path| handed(&design, &views, path).is_empty())
    );
}
