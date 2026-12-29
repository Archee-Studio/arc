use arc_kernel::mesh::{Skin, skin_of};
use crate::lower::{Node, Value};
use arc_kernel::solid::Body;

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

fn own_text<'a>(node: &'a Node, key: &str) -> Option<&'a str> {
    node.fact(key)
        .and_then(Value::text)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn inherit_text(root: &Node, path: &str, key: &str) -> Option<String> {
    let tail = path.strip_prefix(root.path.as_str())?;
    if !tail.is_empty() && !tail.starts_with(['.', '#']) {
        return None;
    }
    let rest = tail.split('#').next()?;
    let mut node = root;
    let mut found = own_text(root, key);
    for segment in rest.split('.').filter(|segment| !segment.is_empty()) {
        let Some(next) = node.find(segment) else {
            break;
        };
        node = next;
        found = own_text(node, key).or(found);
    }
    found.map(str::to_owned)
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
        let display_name = inherit_text(root, &body.path, "name")
            .unwrap_or_else(|| leaf_segment(&body.path));
        let material = inherit_text(root, &body.path, "material")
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

#[cfg(test)]
mod tests {
    use crate::lower::{Node, Value};

    use super::{DEFAULT_MATERIAL, inherit_text, leaf_segment};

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

        let housing_mat = inherit_text(&root, "pump.housing#1", "material")
            .unwrap_or_else(|| DEFAULT_MATERIAL.to_owned());
        let housing_name = inherit_text(&root, "pump.housing#1", "name")
            .unwrap_or_else(|| leaf_segment("pump.housing#1"));
        if housing_mat != "Al 6061" || housing_name != "Main Housing" {
            return Err(format!("unexpected housing: {housing_mat} / {housing_name}"));
        }

        let shaft_mat = inherit_text(&root, "pump.shaft", "material")
            .unwrap_or_else(|| DEFAULT_MATERIAL.to_owned());
        let shaft_name = inherit_text(&root, "pump.shaft", "name")
            .unwrap_or_else(|| leaf_segment("pump.shaft"));
        if shaft_mat != "4140" || shaft_name != "shaft" {
            return Err(format!("unexpected shaft: {shaft_mat} / {shaft_name}"));
        }

        let plain = Node::told("Plain", "plain".to_owned(), Vec::new());
        let plain_mat = inherit_text(&plain, "plain", "material")
            .unwrap_or_else(|| DEFAULT_MATERIAL.to_owned());
        let plain_name = inherit_text(&plain, "plain", "name")
            .unwrap_or_else(|| leaf_segment("plain"));
        if plain_mat != "Steel" || plain_name != "plain" {
            return Err(format!("unexpected plain: {plain_mat} / {plain_name}"));
        }
        Ok(())
    }
}