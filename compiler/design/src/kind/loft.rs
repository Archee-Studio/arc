use arc_solid::{
    FeatureKind, LoftSection, LoftSpec, Pose, Shape, ShellSpec, V3, shell_outline_body,
};

use super::Raw;
use super::build::{Sizes, corners};
use crate::value::Wrong;

pub(super) fn build_shell(sizes: &Sizes<'_>) -> Result<Vec<Raw>, Wrong> {
    let outer = corners(sizes.list("outline"))?;
    let length = sizes.length("length").unwrap_or(0.0);
    let thickness = sizes.length("thickness").unwrap_or(0.0);
    let open_faces: Vec<String> = sizes
        .list("open_faces")
        .iter()
        .filter_map(|v| v.text().map(str::to_owned))
        .collect();
    let spec = ShellSpec {
        thickness,
        open_faces,
    };
    let body = shell_outline_body(&outer, length, &spec, "shell")
        .map_err(|err| Wrong::new(err.to_string(), "reduce `thickness` or widen the outline"))?;
    Ok(body
        .leaves
        .into_iter()
        .map(|leaf| Raw {
            shape: leaf.shape,
            pose: leaf.pose,
            hollow: leaf.cut,
            trims: Vec::new(),
            kind: FeatureKind::Plain,
            edge_kinds: Vec::new(),
        })
        .collect())
}

pub(super) fn build_loft(sizes: &Sizes<'_>) -> Result<Vec<Raw>, Wrong> {
    let start_outline = corners(sizes.list("outline"))?;
    let end_items = sizes.list("outline_end");
    let end_outline = if end_items.is_empty() {
        start_outline.clone()
    } else {
        corners(end_items)?
    };
    let length = sizes.length("length").unwrap_or(0.0);
    if !length.is_finite() || length <= 1e-9 {
        return Err(Wrong::new(
            "`length` must be more than zero",
            "give a positive loft span",
        ));
    }
    let spec = LoftSpec {
        sections: vec![
            LoftSection {
                pose: Pose::new(V3::default(), V3::Y, V3::Z),
                profile: start_outline,
            },
            LoftSection {
                pose: Pose::new(V3::X * length, V3::Y, V3::Z),
                profile: end_outline,
            },
        ],
        closed: false,
        smooth: true,
        samples_per_seg: 4,
        ring_points: 24,
    };
    let rings = spec
        .rings_3d(0.25)
        .map_err(|err| Wrong::new(err.to_string(), "provide valid closed outlines"))?;
    let slice_count = 4_usize;
    let slice_len = length / f64::from(u32::try_from(slice_count).unwrap_or(1));
    let mut out = Vec::with_capacity(slice_count);
    let (Some(r0), Some(r1)) = (rings.first(), rings.last()) else {
        return Err(Wrong::new(
            "loft produced no rings",
            "check section profiles",
        ));
    };
    for idx in 0..slice_count {
        let t = (f64::from(u32::try_from(idx).unwrap_or(0)) + 0.5)
            / f64::from(u32::try_from(slice_count).unwrap_or(1));
        let pts: Vec<(f64, f64)> = r0
            .iter()
            .zip(r1)
            .map(|(a, b)| {
                let p = a.mix(*b, t);
                (p.y, p.z)
            })
            .collect();
        out.push(Raw {
            shape: Shape::Extrude {
                outline: arc_solid::Outline::polygon(&pts),
                length: slice_len,
            },
            pose: Pose::shift(V3::X * (slice_len * f64::from(u32::try_from(idx).unwrap_or(0)))),
            hollow: false,
            trims: Vec::new(),
            kind: FeatureKind::Plain,
            edge_kinds: Vec::new(),
        });
    }
    Ok(out)
}
