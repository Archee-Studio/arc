use crate::{Library, design};

fn load(text: &str) -> Result<crate::Design, String> {
    let lib =
        Library::load("test", &|_| Some(text.to_owned())).map_err(|err| format!("{err:?}"))?;
    design(&lib, None).map(|(built, _)| built).map_err(|errs| {
        errs.into_iter()
            .map(|e| format!("{}: {}", e.message, e.fix))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

#[test]
fn conflicting_joins_name_both_hosts_and_coordinates() {
    let text = "\
arc 0.1.0
part box_pair {
  a = block { length = 40 mm, width = 40 mm, height = 20 mm }
  b = block { length = 40 mm, width = 40 mm, height = 20 mm }
  c = block { length = 10 mm, width = 10 mm, height = 10 mm }
  join b on a.top { at = 60 mm }
  join c on a.top
  join c on b.top
}
";
    let err = load(text).expect_err("expected join disagreement");
    assert!(err.contains("a.top"), "{err}");
    assert!(err.contains("b.top"), "{err}");
    assert!(err.contains('['), "{err}");
}

#[test]
fn single_element_overlap_list_pairs_with_mover() {
    let text = "\
arc 0.1.0
part tri {
  base = block { length = 60 mm, width = 60 mm, height = 10 mm }
  a = block { length = 20 mm, width = 20 mm, height = 20 mm }
  b = block { length = 20 mm, width = 20 mm, height = 20 mm }
  join b on base.top
  join a on base.top { at = 5 mm, overlap = [b] }
}
";
    let built = load(text).expect("single-element overlap should settle");
    assert_eq!(
        built.meets,
        vec![vec!["tri.a".to_owned(), "tri.b".to_owned()]]
    );
}

#[test]
fn empty_overlap_list_is_rejected_with_clear_error() {
    let text = "\
arc 0.1.0
part bad {
  base = block { length = 60 mm, width = 60 mm, height = 10 mm }
  a = block { length = 20 mm, width = 20 mm, height = 20 mm }
  join a on base.top { overlap = [] }
}
";
    let err = load(text).expect_err("empty overlap list should fail");
    assert!(err.contains("overlap"), "{err}");
}

#[test]
fn shared_view_solids_stack_along_shared_axis() {
    let right_plug = "\
arc 0.1.0
part drain_plug {
  body = cylinder { d = 16 mm, length = 12 mm, view = \"right\" }
  undercut = cylinder { d = 12 mm, length = 3 mm, view = \"right\" }
  flange = cylinder { d = 22 mm, length = 4 mm, view = \"right\" }
  head = cylinder { d = 17 mm, length = 8 mm, view = \"right\" }
  join body, undercut, flange, head
}
";
    let built = load(right_plug).expect("shared right view should stack");
    let head = built
        .root
        .nodes
        .iter()
        .find(|n| n.name == "head")
        .expect("head node");
    assert!((head.poses[0].at.x - 19.0).abs() < 1e-6, "{:?}", head.poses);

    let top_stick = "\
arc 0.1.0
part dipstick {
  body = cylinder { d = 6 mm, length = 80 mm, view = \"top\" }
  flange = cylinder { d = 16 mm, length = 4 mm, view = \"top\" }
  head = cylinder { d = 18 mm, length = 15 mm, view = \"top\" }
  join body, flange, head
}
";
    let built = load(top_stick).expect("shared top view should stack");
    let head = built
        .root
        .nodes
        .iter()
        .find(|n| n.name == "head")
        .expect("head node");
    assert!((head.poses[0].at.z - 84.0).abs() < 1e-6, "{:?}", head.poses);
}

#[test]
fn mismatched_or_mixed_view_solids_cannot_stack() {
    let mismatched = "\
arc 0.1.0
part bad_mix {
  body = cylinder { d = 16 mm, length = 12 mm, view = \"right\" }
  head = cylinder { d = 18 mm, length = 8 mm, view = \"top\" }
  join body, head
}
";
    let err = load(mismatched).expect_err("mismatched views should fail");
    assert!(err.contains("right") && err.contains("top"), "{err}");

    let partial = "\
arc 0.1.0
part bad_partial {
  body = cylinder { d = 16 mm, length = 12 mm, view = \"right\" }
  head = cylinder { d = 18 mm, length = 8 mm }
  join body, head
}
";
    let err = load(partial).expect_err("mixed viewed/unviewed should fail");
    assert!(err.contains("cannot be stacked"), "{err}");
}
