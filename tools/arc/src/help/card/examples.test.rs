#[test]
fn examples_pack_covers_ten_contrasts_and_fits_budget() {
    let text = super::render();
    assert!(
        text.len() < 4096,
        "examples pack too large: {} B",
        text.len()
    );
    for needle in [
        "part bracket(span = 120 mm",
        "export seal",
        "cut bore =",
        "d @ H7/k6",
        "within 1%",
        "if span > 100 mm { 12 mm } else { 8 mm }",
        "[[0, 0], [40, 0], [40, 80]] mm",
        "back = 0, bottom = 0",
        "view = \"left\"",
        "arc fmt --fix",
        "arc fix",
    ] {
        assert!(text.contains(needle), "examples pack missing `{needle}`");
    }
}
