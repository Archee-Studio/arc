use arc_kernel::mesh::{Broken, Skin, skin_of};
use arc_kernel::solid::Body;
use arc_machine::{Design, Node, Value, density};
use rayon::prelude::{IntoParallelRefIterator as _, ParallelIterator as _};

const DENSITY_DIMS: [i16; 5] = [-18, 6, 0, 0, 0];
const KG_PER_M3_TO_BASE: f64 = 1e-9;

fn node_density(node: &Node) -> Option<f64> {
    if let Some(given) = node.fact("density").and_then(Value::number)
        && given.dims == DENSITY_DIMS
    {
        return Some(given.base);
    }
    let mat = node.fact("material").and_then(Value::text)?;
    arc_std::materials::lookup_material(mat).map(|spec| spec.density_kg_m3 * KG_PER_M3_TO_BASE)
}

pub(crate) fn body_density(root: &Node, path: &str) -> Option<f64> {
    let rest = path.strip_prefix(root.path.as_str())?;
    if !rest.is_empty() && !rest.starts_with(['.', '#']) {
        return None;
    }
    let mut chain = vec![root];
    let mut node = root;
    let clean = rest.split('#').next().unwrap_or(rest);
    for name in clean.split('.').filter(|name| !name.is_empty()) {
        let Some(next) = node.find(name) else {
            break;
        };
        chain.push(next);
        node = next;
    }
    chain
        .into_iter()
        .rev()
        .find_map(node_density)
        .or_else(|| density(root, path))
}

pub(crate) fn skins_of(bodies: &[Body]) -> Result<Vec<Skin>, Broken> {
    bodies.par_iter().map(skin_of).collect()
}

pub(crate) fn total(design: &Design, bodies: &[Body], skins: &[Skin]) -> Option<f64> {
    let mut sum = 0.0;
    for (body, skin) in bodies.iter().zip(skins) {
        sum += body_density(&design.root, &body.path)? * skin.weight().volume;
    }
    Some(sum)
}

pub(crate) fn part_mass(root: &Node, body: &Body) -> Option<f64> {
    let rho = body_density(root, &body.path)?;
    let vol = skin_of(body).ok()?.weight().volume;
    let mass = rho * vol;
    (mass.is_finite() && mass > 0.0).then_some(mass)
}

pub(crate) fn format_mass(mass: f64) -> String {
    if mass < 1.0 {
        format!("{mass:.3} kg")
    } else if mass < 10.0 {
        format!("{mass:.2} kg")
    } else if mass < 100.0 {
        format!("{mass:.1} kg")
    } else {
        format!("{mass:.0} kg")
    }
}

#[cfg(test)]
mod tests {
    use arc_machine::{Node, Quantity, Value};

    use super::{KG_PER_M3_TO_BASE, body_density};

    fn density_value(kg_m3: f64) -> Value {
        Value::Number(Quantity {
            base: kg_m3 * KG_PER_M3_TO_BASE,
            dims: [-18, 6, 0, 0, 0],
            unit: Some("kg/m^3".to_owned()),
            fit: None,
            worked: false,
        })
    }

    fn material_value(name: &str) -> Value {
        Value::Text(name.to_owned())
    }

    #[test]
    fn child_density_and_material_override_root_density() {
        let mut root = Node::told("asm", "asm".to_owned(), vec![("density", density_value(2700.0))]);
        let steel = Node::told(
            "flywheel",
            "flywheel".to_owned(),
            vec![("material", material_value("Steel"))],
        );
        let brass = Node::told(
            "hub",
            "hub".to_owned(),
            vec![("material", material_value("Brass, Soft Yellow"))],
        );
        let custom = Node::told(
            "weight",
            "weight".to_owned(),
            vec![("density", density_value(8900.0))],
        );
        let unknown = Node::told(
            "spacer",
            "spacer".to_owned(),
            vec![("material", material_value("MysteryAlloy"))],
        );
        root.nodes = vec![steel, brass, custom, unknown];

        assert_eq!(body_density(&root, "asm.flywheel"), Some(7850.0 * KG_PER_M3_TO_BASE));
        assert_eq!(body_density(&root, "asm.hub"), Some(8500.0 * KG_PER_M3_TO_BASE));
        assert_eq!(body_density(&root, "asm.weight"), Some(8900.0 * KG_PER_M3_TO_BASE));
        assert_eq!(body_density(&root, "asm.spacer"), Some(2700.0 * KG_PER_M3_TO_BASE));
    }
}
