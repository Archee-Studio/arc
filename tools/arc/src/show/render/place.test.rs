use super::parse_crop;

#[test]
fn parse_crop_validates_box_coordinates_and_positive_extent() {
    let crop = parse_crop("200, 10, 180, 90").expect("valid crop");
    assert!((crop.low.x - 200.0).abs() < 1e-9);
    assert!((crop.low.y - 10.0).abs() < 1e-9);
    assert!((crop.high.x - 380.0).abs() < 1e-9);
    assert!((crop.high.y - 100.0).abs() < 1e-9);
    assert!(parse_crop("10,20,0,50").is_err());
    assert!(parse_crop("10,20,-5,50").is_err());
    assert!(parse_crop("10,20,30").is_err());
}
