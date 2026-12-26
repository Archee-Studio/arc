use super::design;
use crate::Library;

#[test]
fn missing_part_suggests_nested_suffix_match() {
    let text = "arc 0.1.0\n\npart plate {\n  body = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\n\npart housing {\n  base = plate {}\n}\n\npart reducer {\n  box = housing {}\n}\n";
    let library = Library::load("test.arcl", &|_| Some(text.to_owned())).expect("load");
    let errs = design(&library, Some("box.base")).expect_err("expected missing top-level part");
    assert!(
        errs[0].fix.contains("did you mean `reducer.box.base`?"),
        "{errs:?}"
    );
    let errs2 =
        design(&library, Some("reducer.base")).expect_err("expected missing nested child part");
    assert!(
        errs2[0].fix.contains("did you mean `reducer.box.base`?"),
        "{errs2:?}"
    );
}
