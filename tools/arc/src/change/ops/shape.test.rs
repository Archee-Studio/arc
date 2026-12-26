use arc_geom::sheet::ops::{Item, Look};

use super::points_of;

fn arc(p: [f64; 2], r: f64, a: [f64; 2]) -> Item {
    Item::Arc {
        look: Look {
            layer: "0".to_owned(),
            color: None,
            linetype: None,
            lineweight: None,
            linetype_scale: None,
        },
        p: p.to_vec(),
        r,
        a: a.to_vec(),
    }
}

#[test]
fn an_arc_reaches_only_the_sides_it_sweeps() {
    let left = points_of(&arc([80.0, 50.0], 30.0, [90.0, 270.0]));
    assert!(
        left.iter()
            .all(|[x, _]| (50.0 - 1e-9..=80.0 + 1e-9).contains(x)),
        "{left:?}"
    );
    assert!(left.iter().any(|[x, _]| (*x - 50.0).abs() < 1e-9));
    let wrapped = points_of(&arc([0.0, 0.0], 1.0, [315.0, 45.0]));
    assert!(
        wrapped
            .iter()
            .any(|[x, y]| (*x - 1.0).abs() < 1e-9 && y.abs() < 1e-9)
    );
    assert!(wrapped.iter().all(|[x, _]| *x > 0.5), "{wrapped:?}");
}
