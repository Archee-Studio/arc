pub(crate) mod holes;
pub(crate) mod mates;
pub(crate) mod patterns;
pub(crate) mod ports;
pub(crate) mod stack;

use serde::{Deserialize, Serialize};

use crate::eval::{Engine, Gap};
use crate::lever::Ask;
use crate::library::Library;
use crate::model::{Design, Node};
use crate::value::Value;

pub use holes::{HoleConstraint, MAX_HOLE_STEPS, narrow_hole_candidates, narrow_hole_smallest};
pub use mates::{
    MateClass, MateSpec, classify_node, infer_join_props, infer_mate_fits, mesh_center_distance,
};
pub use patterns::{
    ThroughHardware, ThroughPlan, around_offsets, grid_offsets, mirror_pose, through_plan,
};
pub use ports::{
    DIRECTIONS, along_to_view, deep_merge_records, expand_corner_shorthand, facing_to_flip,
    resolve_export_chain, validate_direction,
};
pub use stack::{StackStep, compute_stack_offsets, stack_chain_summary};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InferredFrom {
    JoinProp,
    StandardEnv,
    MateFit,
    HoleNarrow,
}

impl InferredFrom {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::JoinProp => "join_prop",
            Self::StandardEnv => "standard_env",
            Self::MateFit => "mate_fit",
            Self::HoleNarrow => "hole_narrow",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Inference {
    pub path: String,
    pub field: String,
    pub value: Value,
    pub from: InferredFrom,
    pub note: String,
}

pub fn infer_design(design: &mut Design) -> Vec<Inference> {
    let mut out = Vec::new();
    infer_node(&mut design.root, &mut out);
    out
}

fn infer_node(node: &mut Node, out: &mut Vec<Inference>) {
    infer_join_props(node, out);
    infer_mate_fits(node, out);
    holes::infer_node_holes(node, out);
    for child in &mut node.nodes {
        infer_node(child, out);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineTestResult {
    pub name: String,
    pub part: Option<String>,
    pub pass: bool,
    pub failed: Vec<String>,
}

#[must_use]
pub fn run_inline_tests(library: &Library) -> Vec<InlineTestResult> {
    let mut results = Vec::new();
    let ask = Ask::default();
    let engine = Engine::new(library, &ask);
    let file = library.root();
    let Some(loaded) = library.files.get(file) else {
        return results;
    };
    let all_tests = loaded
        .file
        .tests
        .iter()
        .chain(loaded.file.parts.iter().flat_map(|p| p.tests.iter()));
    for test in all_tests {
        let target = test
            .part
            .as_ref()
            .and_then(|p| library.find(file, &p.text))
            .or_else(|| loaded.main().map(|main| (file, main)));
        let scope_id = target.and_then(|t| engine.root(t, Gap::Quiet));
        let mut failed = Vec::new();
        for (expr, say) in &test.checks {
            let ok = if let Some(id) = scope_id {
                matches!(engine.eval(id, file, expr), Ok(Value::Flag(true)))
            } else {
                matches!(
                    crate::eval::evaluate(expr, &loaded.source, &|_| None),
                    Ok(Value::Flag(true))
                )
            };
            if !ok {
                let text = loaded
                    .source
                    .text
                    .get(expr.span.start..expr.span.end)
                    .unwrap_or("check");
                let msg = say
                    .as_ref()
                    .map_or_else(|| text.to_owned(), |s| format!("{text}: {s}"));
                failed.push(msg);
            }
        }
        results.push(InlineTestResult {
            name: test.name.text.clone(),
            part: test.part.as_ref().map(|p| p.text.clone()),
            pass: failed.is_empty(),
            failed,
        });
    }
    results
}

#[cfg(test)]
#[path = "infer.test.rs"]
mod tests;
