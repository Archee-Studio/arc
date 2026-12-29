#![forbid(unsafe_code)]

mod engine;
mod error;
mod json;
mod knobs;
mod scene;
mod server;

#[cfg(test)]
mod tests;

pub use engine::PlaygroundEngine;
pub use engine::check::{CheckProblem, CheckReport};
pub use error::PlaygroundError;
pub use knobs::discover::synthesize_spec_from_arcl;
pub use knobs::{
    KnobDef, MachineKnobSpec, MetricRule, parse_knob_spec, resolve_contained_path, validate_values,
};
pub use scene::paper::encode_model_glb;
pub use server::{PlaygroundOptions, RunningPlayground, serve_blocking, start_background};
