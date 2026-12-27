use super::stem;

#[test]
fn a_set_goes_where_it_is_told() {
    assert_eq!(stem("d/rig.arcl", None), "d/rig.set");
    assert_eq!(stem("d/rig.arcl", Some("out/")), "out/rig.set");
    assert_eq!(stem("d/rig.arcl", Some("out/all.dxf")), "out/all");
    assert_eq!(stem("d/rig.arcl", Some("out/no.12")), "out/no.12");
}
