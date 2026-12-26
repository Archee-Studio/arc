use arc_design::{Answer, Design, Engine, Fault, Node, Scale};

use crate::analysis::judge;
use crate::error::CfdError;
use crate::heat::heat;
use crate::idealized::{FlowFrom, idealize_runs, network_of};
use crate::network::Network;
use crate::solve::solve;

const HINT: &str = "cfd";

pub const ENGINE: Engine = Engine {
    name: "flow",
    hint: HINT,
    words: crate::words::WORDS,
    check,
};

fn run(network: &Network, path: &str, answer: &mut Answer) -> Result<(), CfdError> {
    network.validate()?;
    if network.flow_cases.is_empty() {
        answer
            .skipped
            .push(format!("{path} has a network and no flow case"));
    }
    for case in &network.flow_cases {
        let solution = solve(network, &case.id)?;
        let warm = heat(&network.for_case(&case.id)?, &solution)?;
        let found = judge(case, &solution, warm.as_ref(), path);
        answer.findings.extend(found.findings);
        answer.skipped.extend(found.skipped);
    }
    Ok(())
}

fn pipes(spec: &FlowFrom) -> Result<Network, CfdError> {
    spec.validate()?;
    network_of(&idealize_runs(&spec.runs, &spec.marks)?.model, spec)
}

fn each(node: &Node, answer: &mut Answer) -> Result<(), Fault> {
    let refuse = |error: CfdError| Fault {
        path: node.path.clone(),
        message: error.to_string(),
        fix: "correct the pipes, the nodes or the flow case".to_owned(),
    };
    let network = if node.hint(HINT, "runs").is_some() {
        pipes(&node.record(HINT, Scale::Metres)?).map_err(refuse)?
    } else {
        node.record(HINT, Scale::Metres)?
    };
    run(&network, &node.path, answer).map_err(refuse)
}

fn check(design: &Design) -> Result<Answer, Fault> {
    let mut answer = Answer::default();
    for node in design.root.walk() {
        if ["branches", "runs"]
            .iter()
            .any(|name| node.hint(HINT, name).is_some())
        {
            each(node, &mut answer)?;
        } else if node.fact(HINT).is_some() {
            answer.skipped.push(format!(
                "{} gives {HINT} no branches or runs to solve",
                node.path
            ));
        }
    }
    Ok(answer)
}
