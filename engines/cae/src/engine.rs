use arc_design::{Answer, Design, Engine, Fault, Node, Scale};
use serde::Deserialize;

use crate::analysis::{Options, judge, solve};
use crate::error::CaeError;
use crate::parts::{Frame, LoadCase};

const HINT: &str = "cae";

pub const ENGINE: Engine = Engine {
    name: "strength",
    hint: HINT,
    words: crate::words::WORDS,
    check,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    frame: Frame,
    #[serde(default)]
    load_case: Option<LoadCase>,
    #[serde(default)]
    safety_factor: Option<f64>,
    #[serde(default)]
    deflection_limit: Option<f64>,
    #[serde(default)]
    elements: Option<u32>,
}

fn run(node: &Node, answer: &mut Answer) -> Result<(), Fault> {
    let job: Job = node.record(HINT, Scale::Metres)?;
    let fault = |error: CaeError| Fault {
        path: node.path.clone(),
        message: error.to_string(),
        fix: "correct the frame, its supports or its loads".to_owned(),
    };
    let mut frame = job.frame;
    frame
        .load_cases
        .get_or_insert_with(Vec::new)
        .extend(job.load_case);
    let default = Options::default();
    let options = Options {
        elements_per_member: job.elements.unwrap_or(default.elements_per_member),
        safety_factor: job.safety_factor,
        deflection_limit_mm: job.deflection_limit.map(|limit| limit * 1e3),
        ..default
    };
    let cases = frame.load_cases.as_deref().unwrap_or(&[]);
    if cases.is_empty() {
        answer
            .skipped
            .push(format!("{} has a frame and no load case", node.path));
    }
    for case in cases {
        let solution = solve(&frame, case.id.as_str(), &options).map_err(fault)?;
        let found = judge(&frame, &solution, &options, &node.path);
        answer.findings.extend(found.findings);
        for line in found.skipped {
            if !answer.skipped.contains(&line) {
                answer.skipped.push(line);
            }
        }
    }
    Ok(())
}

fn check(design: &Design) -> Result<Answer, Fault> {
    let mut answer = Answer::default();
    for node in design.root.walk() {
        if node.hint(HINT, "frame").is_some() {
            run(node, &mut answer)?;
        } else if node.fact(HINT).is_some() {
            answer
                .skipped
                .push(format!("{} gives {HINT} no frame to solve", node.path));
        }
    }
    Ok(answer)
}
