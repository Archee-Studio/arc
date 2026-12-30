use arc_machine::{Node, Quantity, Value};

pub(crate) const DEDUP_TOL: f64 = 0.5;

fn length_fact(node: &Node, names: &[&str]) -> Option<f64> {
    let dims = Quantity::length(0.0).dims;
    names.iter().find_map(|name| {
        node.fact(name)
            .and_then(Value::number)
            .filter(|q| q.dims == dims && q.base.is_finite() && q.base > 0.0)
            .map(|q| q.base)
    })
}

fn plain_fact(node: &Node, names: &[&str]) -> Option<f64> {
    names.iter().find_map(|name| {
        node.fact(name)
            .and_then(Value::number)
            .filter(|q| q.dims == [0; 5] && q.base.is_finite() && q.base > 0.0)
            .map(|q| q.base)
    })
}

fn angle_fact(node: &Node, names: &[&str]) -> Option<f64> {
    names.iter().find_map(|name| {
        node.fact(name)
            .and_then(Value::number)
            .and_then(Quantity::angle)
            .filter(|rad| rad.is_finite())
    })
}

pub(crate) fn root_radius(node: &Node, outer_d: f64) -> Option<f64> {
    let root_d = length_fact(node, &["root_d"])?;
    if !root_d.is_finite() || root_d <= 0.1 || outer_d <= root_d {
        return None;
    }
    let pitch_ok = length_fact(node, &["pitch_d"]).is_none_or(|pitch| pitch > root_d);
    pitch_ok.then_some(root_d / 2.0)
}

pub(crate) fn radius(node: &Node, outer_d: f64) -> Option<f64> {
    let pitch_d = length_fact(node, &["pitch_d"]).or_else(|| {
        let module = length_fact(node, &["module", "m"])?;
        let teeth = plain_fact(node, &["teeth", "z"])?;
        let cos_helix = angle_fact(node, &["helix", "beta"]).unwrap_or(0.0).cos();
        (cos_helix.is_finite() && cos_helix > 1e-6).then_some(module * teeth / cos_helix)
    })?;
    if !pitch_d.is_finite() || pitch_d <= 0.1 || outer_d <= pitch_d {
        return None;
    }
    let tip_ok = length_fact(node, &["tip_d", "throat_d"]).is_none_or(|tip| tip > pitch_d);
    let root_ok = length_fact(node, &["root_d"]).is_none_or(|root| pitch_d > root);
    (tip_ok && root_ok).then_some(pitch_d / 2.0)
}
