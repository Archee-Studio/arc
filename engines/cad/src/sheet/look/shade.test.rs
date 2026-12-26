use super::{
    ALUMINUM, BRASS, BRONZE, CAST_IRON, COPPER, DEFAULT_GRAY, OAK, RUBBER, STEEL, gray_rgb,
    material_base_rgb, shade_rgb,
};

#[test]
fn material_base_rgb_maps_standard_materials() {
    assert_eq!(material_base_rgb(Some("steel")), STEEL);
    assert_eq!(material_base_rgb(Some("C45")), STEEL);
    assert_eq!(material_base_rgb(Some("S235JR")), STEEL);
    assert_eq!(material_base_rgb(Some("brass")), BRASS);
    assert_eq!(material_base_rgb(Some("CuZn39Pb3")), BRASS);
    assert_eq!(material_base_rgb(Some("copper")), COPPER);
    assert_eq!(material_base_rgb(Some("bronze")), BRONZE);
    assert_eq!(material_base_rgb(Some("aluminum 6061")), ALUMINUM);
    assert_eq!(material_base_rgb(Some("AlMgSi1")), ALUMINUM);
    assert_eq!(material_base_rgb(Some("cast iron")), CAST_IRON);
    assert_eq!(material_base_rgb(Some("EN-GJL-250")), CAST_IRON);
    assert_eq!(material_base_rgb(Some("rubber")), RUBBER);
    assert_eq!(material_base_rgb(Some("NBR")), RUBBER);
    assert_eq!(material_base_rgb(Some("oak")), OAK);
    assert_eq!(material_base_rgb(None), DEFAULT_GRAY);
    assert_eq!(material_base_rgb(Some("")), DEFAULT_GRAY);
    assert_eq!(material_base_rgb(Some("custom")), DEFAULT_GRAY);
}

#[test]
fn shade_rgb_and_gray_rgb_modulate_and_clamp() {
    assert_eq!(gray_rgb(0.5), [0.5, 0.5, 0.5]);
    assert_eq!(gray_rgb(1.5), [1.0, 1.0, 1.0]);
    assert_eq!(gray_rgb(-0.2), [0.0, 0.0, 0.0]);
    let dim = shade_rgb(BRASS, 0.5);
    assert!((dim[0] - BRASS[0] * 0.5).abs() < 1e-6);
    assert!((dim[1] - BRASS[1] * 0.5).abs() < 1e-6);
    assert!((dim[2] - BRASS[2] * 0.5).abs() < 1e-6);
    assert_eq!(shade_rgb(STEEL, 2.0), STEEL);
    assert_eq!(shade_rgb(STEEL, -1.0), [0.0, 0.0, 0.0]);
}
