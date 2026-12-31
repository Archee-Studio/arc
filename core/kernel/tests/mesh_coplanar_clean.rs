use std::collections::{HashMap, HashSet};

use arc_kernel::mesh::{Detail, Skin, TriMesh, validate_watertight, whole};
use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

fn box_leaf(path: &str, size: (f64, f64, f64), at: V3) -> Leaf {
    let outline = Outline::polygon(&[
        (0.0, 0.0),
        (size.1, 0.0),
        (size.1, size.2),
        (0.0, size.2),
    ]);
    Leaf::new(
        path,
        Shape::Extrude {
            outline,
            length: size.0,
        },
        Pose::shift(at),
    )
}

fn folded_edge_count(skin: &Skin) -> usize {
    let mut edges: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut normals: Vec<Option<V3>> = Vec::with_capacity(skin.faces.len());
    for (ti, &[a, b, c]) in skin.faces.iter().enumerate() {
        let (pa, pb, pc) = (
            skin.points.get(a).copied().unwrap_or_default(),
            skin.points.get(b).copied().unwrap_or_default(),
            skin.points.get(c).copied().unwrap_or_default(),
        );
        let raw = (pb - pa).cross(pc - pa);
        let len = raw.size();
        normals.push((len > 1e-15).then(|| raw * (1.0 / len)));
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let key = if u < v { (u, v) } else { (v, u) };
            edges.entry(key).or_default().push(ti);
        }
    }
    edges
        .values()
        .filter(|list| {
            let [t1, t2] = list.as_slice() else {
                return false;
            };
            let (Some(n1), Some(n2)) = (
                normals.get(*t1).copied().flatten(),
                normals.get(*t2).copied().flatten(),
            ) else {
                return false;
            };
            n1.dot(n2) <= -0.9999
        })
        .count()
}

fn shell_count(skin: &Skin) -> usize {
    let n = skin.faces.len();
    let mut parent: Vec<usize> = (0..n).collect();
    let find = |links: &mut [usize], mut x: usize| {
        while let Some(p) = links.get(x).copied().filter(|&p| p != x) {
            x = p;
        }
        x
    };
    let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
    for (ti, &[a, b, c]) in skin.faces.iter().enumerate() {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let key = if u < v { (u, v) } else { (v, u) };
            if let Some(&prev) = edges.get(&key) {
                let ra = find(&mut parent, prev);
                let rb = find(&mut parent, ti);
                if ra != rb
                    && let Some(slot) = parent.get_mut(ra)
                {
                    *slot = rb;
                }
            } else {
                edges.insert(key, ti);
            }
        }
    }
    let mut roots = HashSet::new();
    for ti in 0..n {
        let _inserted = roots.insert(find(&mut parent, ti));
    }
    roots.len()
}

fn check(cond: bool, msg: String) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg) }
}

#[test]
fn coplanar_flange_and_lug_union_is_clean_single_shell() -> Result<(), String> {
    let flange = box_leaf("housing.rim", (12.0, 60.0, 40.0), V3::new(0.0, 0.0, 0.0));
    let lug = box_leaf("housing.lug", (28.0, 60.0, 40.0), V3::new(-28.0, 0.0, 0.0));
    let mut cut_hole = box_leaf("housing.bore", (50.0, 12.0, 12.0), V3::new(-32.0, 24.0, 14.0));
    cut_hole.cut = true;
    let body = Body {
        path: "housing.base".to_owned(),
        leaves: vec![flange, lug, cut_hole],
    };
    let detail = Detail {
        sag: 0.05,
        fair: true,
    };
    let skin = whole(&body, detail).map_err(|e| e.to_string())?;
    let expected_vol = 40.0 * 60.0 * 40.0 - 40.0 * 12.0 * 12.0;
    let vol = skin.weight().volume;
    check((vol - expected_vol).abs() < 1e-3, format!("vol {vol} vs {expected_vol}"))?;
    check(shell_count(&skin) == 1, "expected 1 shell".to_owned())?;
    check(folded_edge_count(&skin) == 0, "expected 0 folded edges".to_owned())?;
    let mesh = TriMesh::of_skin("housing.base", &skin, 1e-3).map_err(|e| e.to_string())?;
    let report = validate_watertight(&mesh).map_err(|e| e.to_string())?;
    check(report.is_oriented_manifold, format!("{report:?}"))?;
    Ok(())
}

#[test]
fn coplanar_opposing_sheet_and_micro_void_are_removed_without_holes() -> Result<(), String> {
    let flange = box_leaf("casing.rim", (12.0, 80.0, 80.0), V3::new(0.0, 0.0, 0.0));
    let mut cut_void = box_leaf("casing.pinch", (0.04, 1.0, 0.6), V3::new(5.0, 40.0, 40.0));
    cut_void.cut = true;
    let body = Body {
        path: "casing.base".to_owned(),
        leaves: vec![flange, cut_void],
    };
    let detail = Detail {
        sag: 0.05,
        fair: true,
    };
    let skin = whole(&body, detail).map_err(|e| e.to_string())?;
    check(shell_count(&skin) == 1, "micro-void shell should be swept".to_owned())?;
    check(folded_edge_count(&skin) == 0, "expected 0 folded edges".to_owned())?;
    let mesh = TriMesh::of_skin("casing.base", &skin, 1e-3).map_err(|e| e.to_string())?;
    let report = validate_watertight(&mesh).map_err(|e| e.to_string())?;
    check(report.is_oriented_manifold, format!("{report:?}"))?;
    let expected_vol = 12.0 * 80.0 * 80.0;
    let vol = skin.weight().volume;
    check((vol - expected_vol).abs() < 1.0, format!("vol {vol} vs {expected_vol}"))?;
    Ok(())
}

#[test]
fn real_internal_cavity_is_preserved() -> Result<(), String> {
    let outer = box_leaf("vessel.wall", (100.0, 100.0, 100.0), V3::new(0.0, 0.0, 0.0));
    let mut cavity = box_leaf("vessel.cavity", (40.0, 40.0, 40.0), V3::new(30.0, 30.0, 30.0));
    cavity.cut = true;
    let body = Body {
        path: "vessel.shell".to_owned(),
        leaves: vec![outer, cavity],
    };
    let detail = Detail {
        sag: 0.05,
        fair: true,
    };
    let skin = whole(&body, detail).map_err(|e| e.to_string())?;
    check(shell_count(&skin) == 2, "real cavity must be preserved".to_owned())?;
    let expected_vol = 100.0_f64.powi(3) - 40.0_f64.powi(3);
    let vol = skin.weight().volume;
    check((vol - expected_vol).abs() < 1.0, format!("vol {vol} vs {expected_vol}"))?;
    Ok(())
}
