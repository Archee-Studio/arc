use arc_compiler::eval::{EvaluatedPart, Value as EvalValue};
use arc_kernel::solid::Pose;

use super::{JoinsMap, SolvedOverlay, blank, child_path, convert_part_node, convert_value};
use crate::error::MachineError;
use crate::model::{Fact, Node, Seat};

pub(super) fn convert_shell_node(
    name: String,
    path: String,
    part: &EvaluatedPart,
    cut: bool,
    solved: Option<&SolvedOverlay>,
    joins: &mut JoinsMap,
) -> Result<Node, MachineError> {
    let inner_val = part
        .fields
        .get("arg0")
        .or_else(|| part.fields.get("inner"))
        .or_else(|| part.fields.get("body"))
        .or_else(|| part.fields.get("shape"));
    let Some(EvalValue::PartInstance(inner_part)) = inner_val else {
        return Err(MachineError::Design(format!(
            "{path}: `shell` needs a shape as its first argument"
        )));
    };
    let inner_node = convert_part_node(
        "inner".to_owned(),
        child_path(&path, "inner"),
        inner_part,
        false,
        solved,
        joins,
    )?;
    let mut facts = Vec::new();
    for (key, value) in &part.fields {
        if matches!(key.as_str(), "arg0" | "inner" | "body" | "shape") || blank(value) {
            continue;
        }
        let converted = convert_value(value, solved, &path)?;
        let mut fact = Fact::new(key.clone(), converted, true, false);
        fact.per = part.per.get(key).cloned();
        facts.push(fact);
    }
    Ok(Node {
        name,
        path,
        of: "shell".to_owned(),
        solid: true,
        cut,
        fused: false,
        facts,
        poses: vec![Pose::default()],
        pieces: Vec::new(),
        piece_kinds: Vec::new(),
        piece_edge_kinds: Vec::new(),
        host: None,
        seat: Seat::default(),
        sunk: None,
        loose: false,
        shifts: Vec::new(),
        evens: Vec::new(),
        rounds: Vec::new(),
        rests: Vec::new(),
        role: None,
        topo_id: Some(part.topo_id),
        paper: None,
        gone: Vec::new(),
        per: part.per.get("").cloned(),
        joins: Vec::new(),
        nodes: vec![inner_node],
    })
}
