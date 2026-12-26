use arc_design::{Design, Fault, Node, Piece, Scale, Value, read};
use arc_solid::{Outline, Shape};

use crate::geometry::{ArcPart, Feature, FeatureOp, Point, Section};
use crate::shop::Shop;

pub(crate) const HINT: &str = "dfm";
const SHOP: &str = "shop";

pub(crate) fn shopped(node: &Node) -> bool {
    node.hint(HINT, SHOP).is_some()
}

pub(crate) fn shop(node: &Node) -> Result<Option<Shop>, String> {
    let Some(value) = node.hint(HINT, SHOP) else {
        return Ok(None);
    };
    let shop: Shop = read(value, Scale::Millimetres)?;
    shop.wrong()
        .map_or(Ok(Some(shop)), |wrong| Err(wrong.to_owned()))
}

pub(crate) fn made_here(node: &Node) -> Box<dyn Iterator<Item = &Node> + '_> {
    let inner = node.nodes.iter().filter(|child| !shopped(child));
    Box::new(std::iter::once(node).chain(inner.flat_map(made_here)))
}

fn profile(outline: &Outline) -> Vec<Point> {
    outline
        .vertices
        .iter()
        .map(|vertex| [vertex.x, vertex.y])
        .collect()
}

fn section(piece: &Piece, shift: f64) -> Section {
    match &piece.shape {
        Shape::Extrude { outline, length } => Section::Extrude {
            depth: *length,
            z_start: shift + piece.pose.at.x,
            profile: profile(outline),
        },
        Shape::Turn { outline, .. } => Section::Revolve {
            profile: profile(outline),
        },
    }
}

fn bore(node: &Node) -> Option<(f64, f64)> {
    let turned = node
        .walk()
        .flat_map(|inner| &inner.pieces)
        .filter(|piece| piece.cut)
        .find_map(|piece| match &piece.shape {
            Shape::Turn { outline, .. } => Some(outline),
            Shape::Extrude { .. } => None,
        })?;
    let axial = turned.vertices.iter().map(|vertex| vertex.x);
    let radial = turned.vertices.iter().map(|vertex| vertex.y);
    let (low, high) = axial.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
        (low.min(x), high.max(x))
    });
    let radius = radial.fold(0.0_f64, f64::max);
    Some((2.0 * radius, high - low))
}

fn length(node: &Node, name: &str) -> Option<f64> {
    node.hint(HINT, name)?
        .number()
        .map(|quantity| quantity.base)
}

fn operation(node: &Node) -> Option<FeatureOp> {
    let process = node.hint(HINT, "process")?.text()?;
    Some(match process {
        "drill" => {
            let found = bore(node);
            let diameter = length(node, "diameter").or(found.map(|(diameter, _)| diameter));
            let depth = length(node, "depth").or(found.map(|(_, depth)| depth));
            match (diameter, depth) {
                (Some(diameter), Some(depth)) => FeatureOp::Drill { diameter, depth },
                _ => FeatureOp::Other,
            }
        }
        "bend" => {
            length(node, "radius").map_or(FeatureOp::Other, |inside_r| FeatureOp::Bend { inside_r })
        }
        "mill" => {
            length(node, "radius").map_or(FeatureOp::Other, |tool_r| FeatureOp::Mill { tool_r })
        }
        _ => FeatureOp::Other,
    })
}

pub(crate) fn fault(node: &Node) -> Option<Fault> {
    let process = node.hint(HINT, "process")?;
    let wrong = match (Value::text(process), operation(node)) {
        (Some("drill"), Some(FeatureOp::Other)) => "a drill needs diameter and depth",
        (Some("bend" | "mill"), Some(FeatureOp::Other)) => "this process needs a radius",
        (Some("drill" | "bend" | "mill"), _) => return None,
        _ => "process is not one Arc knows",
    };
    Some(Fault {
        path: node.path.clone(),
        message: wrong.to_owned(),
        fix: "write process = \"drill\", \"bend\" with radius, or \"mill\" with radius".to_owned(),
    })
}

fn features(node: &Node) -> Vec<Feature> {
    let Some(operation) = operation(node) else {
        return Vec::new();
    };
    let many = node.poses.len() > 1;
    node.poses
        .iter()
        .enumerate()
        .map(|(index, pose)| Feature {
            id: if many {
                format!("{}_{}", node.name, index + 1)
            } else {
                node.name.clone()
            },
            origin: [pose.at.y, pose.at.z, pose.at.x],
            axis: [pose.x.y, pose.x.z, pose.x.x],
            operations: vec![operation.clone()],
        })
        .collect()
}

impl ArcPart {
    #[must_use]
    pub fn from_node(node: &Node) -> Self {
        let mut part = Self {
            name: node.name.clone(),
            kind: node.of.clone(),
            sections: Vec::new(),
            features: Vec::new(),
        };
        for inner in made_here(node) {
            let shift = inner.poses.first().map_or(0.0, |pose| pose.at.x);
            part.sections.extend(
                inner
                    .pieces
                    .iter()
                    .filter(|piece| !piece.cut)
                    .map(|piece| section(piece, shift)),
            );
            part.features.extend(features(inner));
        }
        part
    }

    #[must_use]
    pub fn from_design(design: &Design) -> Self {
        Self::from_node(&design.root)
    }
}
