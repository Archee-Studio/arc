use arc_solid::{FeatureKind, RouteRequest, V3, route};

use super::Raw;
use super::build::Sizes;
use crate::value::{Value, Wrong};

fn point3(items: &[Value], name: &str) -> Result<V3, Wrong> {
    let wrong = || Wrong::new(format!("`{name}` must be [x, y, z]"), "write three lengths");
    if items.len() != 3 {
        return Err(wrong());
    }
    let vals: Vec<f64> = items
        .iter()
        .filter_map(|v| v.number().map(|q| q.base))
        .collect();
    let [x, y, z] = *vals.as_slice() else {
        return Err(wrong());
    };
    Ok(V3::new(x, y, z))
}

pub(super) fn build_route(sizes: &Sizes<'_>) -> Result<Vec<Raw>, Wrong> {
    let start = point3(sizes.list("start"), "start")?;
    let end = point3(sizes.list("end"), "end")?;
    let d = sizes.length("d").unwrap_or(0.0);
    let pipe_radius = d * 0.5;
    let bend_radius = sizes.length("bend").unwrap_or(d);
    let clearance = sizes.length("clearance").unwrap_or(0.0);
    let step = sizes.length("step").unwrap_or(0.0);
    let octilinear = sizes
        .fields
        .iter()
        .find(|(name, _)| name == "octilinear")
        .and_then(|(_, v)| v.flag())
        .unwrap_or(false);
    let req = RouteRequest {
        start,
        start_dir: V3::default(),
        end,
        end_dir: V3::default(),
        pipe_radius,
        bend_radius,
        clearance,
        step,
        obstacles: Vec::new(),
        padding: 0.0,
        octilinear,
        max_nodes: 200_000,
    };
    let result = route(&req).map_err(|err| {
        Wrong::new(
            err.to_string(),
            "check start, end, diameter, bend, and clearance",
        )
    })?;
    let body = result
        .to_body("route", pipe_radius, bend_radius)
        .map_err(|err| Wrong::new(err.to_string(), "adjust bend radius or pipe diameter"))?;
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
