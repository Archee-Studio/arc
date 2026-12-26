use super::lacks_fix;

#[test]
fn lacks_fix_names_exact_arc_dsl_keys() {
    let fix = lacks_fix(&["material", "scale", "unit", "general tolerance"]);
    assert!(fix.contains("material = \"C45\""), "{fix}");
    assert!(fix.contains("scale = 1 inside cad = { ... }"), "{fix}");
    assert!(fix.contains("mm or inch"), "{fix}");
    assert!(
        fix.contains("general = \"ISO 2768-mK\" inside cad = { ... }"),
        "{fix}"
    );
}
