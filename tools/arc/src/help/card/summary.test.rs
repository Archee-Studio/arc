use super::show;

#[test]
fn card_match_filters_material_and_std_overview() {
    let (mat, ok) = show("std/material.arcl", &[], &["C45".to_owned()]).expect("material C45");
    assert!(ok);
    assert!(mat.contains("C45"), "{mat}");

    let (std_hit, ok_std) = show("std", &[], &["worm|gearbox".to_owned()]).expect("std pipe match");
    assert!(ok_std);
    assert!(
        std_hit.contains("worm") || std_hit.contains("gearbox"),
        "{std_hit}"
    );
}
