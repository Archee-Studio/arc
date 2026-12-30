use arc_kernel::mesh::{Skin, skin_of};
use arc_machine::Node;
use arc_kernel::solid::{Body, overlap};

use crate::error::PaperError;
use crate::project::part::thread;
use crate::project::view::sight::listed;

mod teeth;

pub use self::teeth::{BevelToothHint, GearToothHint};

const DEFAULT_MATERIAL: &str = "Steel";
const RUN_INTO: f64 = 0.5;

#[derive(Debug, Clone)]
pub struct SolidPart {
    pub path: String,
    pub display_name: String,
    pub material: String,
    pub skin: Skin,
    pub gear_teeth: Option<GearToothHint>,
    pub bevel_teeth: Option<BevelToothHint>,
}

fn leaf_segment(path: &str) -> String {
    path.rsplit('.')
        .find(|segment| !segment.is_empty())
        .unwrap_or(path)
        .to_owned()
}

pub(crate) fn solid_parts(root: &Node, bodies: &[Body]) -> Result<Vec<SolidPart>, PaperError> {
    let mut out = Vec::with_capacity(bodies.len());
    for body in bodies {
        let skin = skin_of(body).map_err(|err| PaperError::Write(format!("{err:?}")))?;
        let display_name = root.stated(&body.path, "name")
            .unwrap_or_else(|| leaf_segment(&body.path));
        let material = root.stated(&body.path, "material")
            .unwrap_or_else(|| DEFAULT_MATERIAL.to_owned());
        let gear_teeth = teeth::extract_gear_teeth(root, body);
        let bevel_teeth = teeth::extract_bevel_teeth(root, body);
        out.push(SolidPart {
            path: body.path.clone(),
            display_name,
            material,
            skin,
            gear_teeth,
            bevel_teeth,
        });
    }
    Ok(out)
}

pub(crate) fn run_into(root: &Node, bodies: &[Body], stated: &[Vec<String>]) -> Vec<String> {
    let threads = thread::read(root).0;
    let holds = |name: &String, body: &Body| listed(std::slice::from_ref(name), &body.path);
    let screwed = |body: &Body| {
        let own = |item: &thread::Thread| !item.hole && listed(std::slice::from_ref(&body.path), &item.path);
        threads.iter().any(own)
    };
    let meant = |a: &Body, b: &Body| {
        stated.iter().any(|group| {
            let spot = |body: &Body| group.iter().position(|name| holds(name, body));
            matches!((spot(a), spot(b)), (Some(one), Some(two)) if one != two)
        })
    };
    let plain = |body: &Body| body.path.split('#').next().unwrap_or_default().to_owned();
    let mut out = Vec::new();
    for (index, a) in bodies.iter().enumerate() {
        for b in bodies.iter().skip(index + 1) {
            let hint = root.mesh_hint(&a.path, &b.path).map_or_else(String::new, |hint| format!("; {hint}"));
            let text = format!("{} and {} run into each other{hint}", plain(a), plain(b));
            if !out.contains(&text)
                && !screwed(a)
                && !screwed(b)
                && !meant(a, b)
                && overlap(a, b, RUN_INTO).is_some()
            {
                out.push(text);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use arc_machine::{Node, Value};

    use super::{DEFAULT_MATERIAL, leaf_segment};

    #[test]
    fn inherits_material_and_name_with_fallbacks() -> Result<(), String> {
        let mut root = Node::told(
            "Pump",
            "pump".to_owned(),
            vec![("material", Value::Text("Al 6061".to_owned()))],
        );
        let mut housing = Node::told(
            "Housing",
            "pump.housing".to_owned(),
            vec![("name", Value::Text("Main Housing".to_owned()))],
        );
        housing.name = "housing".to_owned();
        let mut shaft = Node::told(
            "Shaft",
            "pump.shaft".to_owned(),
            vec![("material", Value::Text("4140".to_owned()))],
        );
        shaft.name = "shaft".to_owned();
        root.nodes.push(housing);
        root.nodes.push(shaft);

        let housing_mat = root.stated("pump.housing#1", "material")
            .unwrap_or_else(|| DEFAULT_MATERIAL.to_owned());
        let housing_name = root.stated("pump.housing#1", "name")
            .unwrap_or_else(|| leaf_segment("pump.housing#1"));
        if housing_mat != "Al 6061" || housing_name != "Main Housing" {
            return Err(format!("unexpected housing: {housing_mat} / {housing_name}"));
        }

        let shaft_mat = root.stated("pump.shaft", "material")
            .unwrap_or_else(|| DEFAULT_MATERIAL.to_owned());
        let shaft_name = root.stated("pump.shaft", "name")
            .unwrap_or_else(|| leaf_segment("pump.shaft"));
        if shaft_mat != "4140" || shaft_name != "shaft" {
            return Err(format!("unexpected shaft: {shaft_mat} / {shaft_name}"));
        }

        let plain = Node::told("Plain", "plain".to_owned(), Vec::new());
        let plain_mat = plain.stated("plain", "material")
            .unwrap_or_else(|| DEFAULT_MATERIAL.to_owned());
        let plain_name = plain.stated("plain", "name")
            .unwrap_or_else(|| leaf_segment("plain"));
        if plain_mat != "Steel" || plain_name != "plain" {
            return Err(format!("unexpected plain: {plain_mat} / {plain_name}"));
        }
        Ok(())
    }
}