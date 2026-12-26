use arc_cad::{Item, compose, general_limit};

use crate::load;

#[test]
fn fit_symbols_render_deviations_for_hole_and_shaft() {
    let src = "part bush {\n  outer = cylinder { d = fit(60 mm, \"k6\"), length = 40 mm }\n  bore = cylinder { d = fit(40 mm, \"H7\"), length = 40 mm, cut = true }\n  join bore in outer.end\n  cad = { standard = \"ISO\", views = [\"section\"] }\n}\n";
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let labels: Vec<&str> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim.label.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        labels
            .iter()
            .any(|label| label.contains("H7") && label.contains("+0.025")),
        "{labels:?}"
    );
    assert!(
        labels
            .iter()
            .any(|label| label.contains("k6") && label.contains("+0.021")),
        "{labels:?}"
    );
    assert_eq!(general_limit('m', 40.0), Some(0.3));
    assert_eq!(general_limit('f', 60.0), Some(0.15));
}
