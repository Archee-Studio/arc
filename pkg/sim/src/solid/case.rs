use arc_kernel::solid::{Body, Leaf, V3};
use arc_machine::{Dims, Machine, Node, Part, Value, face};
use arc_std::norms::materials::{MaterialSpec, lookup_material};

use super::surface::surfaces;
use super::{Answer, Case, Face, Load, Push};

const FORCE: Dims = [6, 6, -12, 0, 0];
const STRESS: Dims = [-6, 6, -12, 0, 0];
const TORQUE: Dims = [12, 6, -12, 0, -6];
const FINE: f64 = 0.6;
const APART: f64 = 5.0;
const MORE: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub material: &'static str,
    pub limit_mpa: f64,
    pub coarse: Answer,
    pub fine: Answer,
    pub on: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Strength {
    pub part: String,
    pub found: Result<Found, String>,
}

impl Found {
    #[must_use]
    pub fn reserve(&self) -> f64 {
        self.limit_mpa / self.fine.stress_mpa
    }

    #[must_use]
    pub fn apart(&self) -> f64 {
        (self.fine.stress_mpa / self.coarse.stress_mpa - 1.0) * 100.0
    }

    #[must_use]
    pub fn doubt(&self) -> Option<String> {
        let apart = self.apart();
        if self.fine.nodes <= self.coarse.nodes {
            return Some("the mesh is too coarse: this solid needs more elements than Arc divides it into".to_owned());
        }
        if self.fine.nodes < self.coarse.nodes * MORE {
            let growth = self
                .fine
                .nodes
                .saturating_sub(self.coarse.nodes)
                .saturating_mul(100)
                / self.coarse.nodes.max(1);
            return Some(format!(
                "the mesh hit Arc's element limit: refinement grew nodes by only {growth}% (stress changed {apart:+.1} %); fewer than {MORE}x nodes cannot confirm convergence"
            ));
        }
        (apart.abs() > APART).then(|| {
            format!("the mesh is too coarse here: a finer one changes the greatest stress by {apart:+.1} %")
        })
    }
}

fn number(value: &Value, dims: Dims, what: &str) -> Result<f64, String> {
    match value.number() {
        Some(size) if size.dims == dims => Ok(size.base),
        _ => Err(format!("a load states its {what} as {}", value.what())),
    }
}

fn plain(path: &str) -> &str {
    path.split('#').next().unwrap_or(path)
}

fn faces(node: &Node, body: &Body, name: &str) -> Result<Vec<Face>, String> {
    let unknown = || format!("`{name}` is not a face of this part; write a shape and its face, such as \"body.end\"");
    let (shape, side) = name.rsplit_once('.').ok_or_else(unknown)?;
    let shape = node.find(shape).filter(|shape| shape.solid).ok_or_else(unknown)?;
    let pose = face(shape, side).ok_or_else(unknown)?;
    let round = match (side, shape.fact("d").and_then(Value::number)) {
        ("side", Some(d)) => Some(d.base / 2.0),
        _ => None,
    };
    let own = body.leaves.iter().filter(|leaf| plain(&leaf.path) == shape.path);
    let found: Vec<Face> = own
        .map(|leaf| {
            let (at, way) = if round.is_some() { (V3::default(), V3::X) } else { (pose.at, pose.x) };
            Face {
                name: name.to_owned(),
                at: leaf.pose.apply(at),
                way: leaf.pose.turn(way),
                radius: round,
                bounds: leaf.bounds,
            }
        })
        .collect();
    if found.is_empty() { Err(unknown()) } else { Ok(found) }
}

fn load(node: &Node, body: &Body, value: &Value) -> Result<Vec<Load>, String> {
    let name = value.field("on").and_then(Value::text).ok_or("a load needs `on`, the face it acts on")?;
    let on = faces(node, body, name)?;
    let mut out = Vec::new();
    if let Some(force) = value.field("force") {
        let Value::List(parts) = force else {
            return Err("a force is a list of three, along x, y and z".to_owned());
        };
        let parts: Vec<f64> =
            parts.iter().map(|part| number(part, FORCE, "force")).collect::<Result<_, _>>()?;
        let [x, y, z] = parts.as_slice() else {
            return Err("a force is a list of three, along x, y and z".to_owned());
        };
        out.push(Push::Force(V3::new(*x, *y, *z) * 1e-3));
    }
    if let Some(pressure) = value.field("pressure") {
        out.push(Push::Pressure(number(pressure, STRESS, "pressure")? * 1e-3));
    }
    if let Some(torque) = value.field("torque") {
        if on.len() > 1 {
            return Err(format!("the torque on `{name}` meets {} faces; name one", on.len()));
        }
        out.push(Push::Torque(number(torque, TORQUE, "torque")? * 1e-3));
    }
    if out.is_empty() {
        return Err(format!("the load on `{name}` has no force, pressure or torque"));
    }
    Ok(out.into_iter().map(|push| Load { on: on.clone(), push }).collect())
}

fn known(material: Option<&str>) -> Result<&'static MaterialSpec, String> {
    let Some(text) = material else {
        return Err("the part states no material, so its limit is unknown".to_owned());
    };
    let key = |text: &str| -> String {
        text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
    };
    let whole = key(text);
    lookup_material(text)
        .filter(|row| {
            let words = row.name.split(|c: char| !c.is_ascii_alphanumeric());
            let mut grades = words.filter(|word| word.contains(|c: char| c.is_ascii_digit()));
            grades.any(|grade| whole.contains(&key(grade)))
        })
        .ok_or_else(|| {
            format!("the limit of `{text}` is unknown to Arc; it knows grades such as C45, S355 and 42CrMo4")
        })
}

fn own_frame(part: &Part<'_>) -> Body {
    let back = part.pose.inverse();
    let moved = |leaf: &Leaf| {
        let mut leaf = leaf.clone();
        leaf.pose = back.then(&leaf.pose);
        leaf.back = leaf.pose.inverse();
        leaf.bounds = leaf.shape.bounds().moved(&leaf.pose);
        leaf
    };
    Body {
        path: part.body.path.clone(),
        leaves: part.body.leaves.iter().map(moved).collect(),
    }
}

fn strength(node: &Node, part: &Part<'_>, sim: &Value) -> Result<Found, String> {
    let list = |name: &str| match sim.field(name) {
        Some(Value::List(items)) => items.as_slice(),
        _ => &[],
    };
    if list("supports").is_empty() && list("bearings").is_empty() {
        return Err("no support: name the faces that are held in `supports`, or the round ones that run in `bearings`".to_owned());
    }
    if list("loads").is_empty() {
        return Err("no load: say what acts on the part in `loads`".to_owned());
    }
    let row = known(part.material.as_deref())?;
    let body = own_frame(part);
    let named = |list: &[Value]| -> Result<Vec<Face>, String> {
        let mut out = Vec::new();
        for name in list {
            out.extend(faces(node, &body, name.text().ok_or("a support is the name of a face")?)?);
        }
        Ok(out)
    };
    let (supports, bearings) = (named(list("supports"))?, named(list("bearings"))?);
    if let Some(flat) = bearings.iter().find(|face| face.radius.is_none()) {
        return Err(format!("`{}` is flat; a bearing sits on a round side", flat.name));
    }
    let mut loads = Vec::new();
    for value in list("loads") {
        loads.extend(load(node, &body, value)?);
    }
    let case = Case {
        youngs_mpa: row.youngs_gpa * 1e3,
        poisson: row.poisson,
        supports,
        bearings,
        loads,
        body,
    };
    let run = |scale: f64| {
        if row.is_brittle {
            case.solve_brittle(scale, row.s_ut_mpa, row.s_uc_mpa)
        } else {
            case.solve(scale)
        }
        .map_err(|err| err.to_string())
    };
    let (coarse, fine) = (run(1.0)?, run(FINE)?);
    if fine.stress_mpa <= 0.0 || coarse.stress_mpa <= 0.0 {
        return Err("the loads leave no stress in the part".to_owned());
    }
    let near = case.body.bounds().map_or(0.0, |area| area.size().size()) * 1e-6;
    let mut on: Vec<String> = surfaces(&case.body.leaves)
        .into_iter()
        .filter(|surface| {
            surface.bounds.holds(fine.stress_at, near) && surface.read(fine.stress_at).0.abs() < near
        })
        .map(|surface| surface.path)
        .collect();
    on.sort();
    on.dedup();
    let limit_mpa = if row.is_brittle { row.s_ut_mpa } else { row.yield_mpa };
    Ok(Found { material: row.name, limit_mpa, coarse, fine, on })
}

#[must_use]
pub fn strengths(machine: &Machine) -> Vec<Strength> {
    let parts = machine.parts();
    let asked = machine.design.root.walk().filter_map(|node| Some((node, node.fact("sim")?)));
    asked
        .map(|(node, sim)| {
            let part = parts.iter().find(|part| plain(part.path) == node.path);
            let found = part
                .ok_or_else(|| "it is not one solid; state loads in a part that is".to_owned())
                .and_then(|part| strength(node, part, sim));
            Strength { part: node.path.clone(), found }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_answer(nodes: usize, stress_mpa: f64) -> Answer {
        Answer {
            stress_mpa,
            stress_at: V3::default(),
            moved_mm: 0.0,
            moved_at: V3::default(),
            volume_mm3: 1.0,
            elements: nodes,
            nodes,
            poorest: 1.0,
            von_mises_mpa: Some(stress_mpa),
            brittle_fi: None,
            brittle_sf: None,
            points: Vec::new(),
        }
    }

    fn sample_found(c_nodes: usize, c_stress: f64, f_nodes: usize, f_stress: f64) -> Found {
        Found {
            material: "C45",
            limit_mpa: 360.0,
            coarse: sample_answer(c_nodes, c_stress),
            fine: sample_answer(f_nodes, f_stress),
            on: Vec::new(),
        }
    }

    #[test]
    fn doubt_distinguishes_capped_refinement_ratio_without_faking_convergence() {
        let same = sample_found(100, 50.0, 100, 50.0).doubt();
        assert_eq!(
            same.as_deref(),
            Some("the mesh is too coarse: this solid needs more elements than Arc divides it into")
        );

        let partial = sample_found(100, 53.2, 127, 55.3).doubt();
        assert!(
            partial
                .as_deref()
                .is_some_and(|msg| msg.contains("27%") && msg.contains("fewer than 2x nodes")),
            "unexpected partial message: {partial:?}"
        );

        let settled = sample_found(100, 53.2, 200, 55.3).doubt();
        assert_eq!(settled, None);

        let diverging = sample_found(100, 50.0, 200, 55.0).doubt();
        assert!(
            diverging.as_deref().is_some_and(|msg| msg.contains("+10.0 %")),
            "unexpected diverging message: {diverging:?}"
        );
    }
}
