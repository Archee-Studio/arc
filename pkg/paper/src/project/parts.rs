use arc_kernel::mesh::{Skin, skin_of};
use arc_kernel::solid::Body;
use arc_machine::{Design, Node};

use crate::error::PaperError;

mod teeth;

pub use self::teeth::{BevelToothHint, GearToothHint};

const DEFAULT_MATERIAL: &str = "Steel";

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

pub(crate) fn run_into(design: &Design, bodies: &[Body]) -> Vec<String> {
    let found = match design.solids(bodies).and_then(|solids| solids.clashes(0.0)) {
        Ok(found) => found,
        Err(why) => return vec![format!("warning: the parts are not compared with each other: {why}")],
    };
    let plain = |path: &str| path.split('#').next().unwrap_or_default().to_owned();
    let mut out = Vec::new();
    let met = found.met.iter().map(|clash| {
        let (a, b) = (&clash.body_a, &clash.body_b);
        let hint = design.root.mesh_hint(a, b).map_or_else(String::new, |hint| format!("; {hint}"));
        format!("{} and {} run into each other{hint}", plain(a), plain(b))
    });
    let twins = found.twins.iter().map(|twin| format!("{} and {} are the same part in the same place", twin.body_a, twin.body_b));
    for text in met.chain(twins) {
        if !out.contains(&text) {
            out.push(text);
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