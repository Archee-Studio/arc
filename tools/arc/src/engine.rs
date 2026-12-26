use std::collections::BTreeMap;

use arc_design::{Answer, Ask, Design, Engine, Fault, Finding, Node};
use arc_dossier::Study;
use arc_syntax::Lines as _;
use serde::Serialize;

use crate::folder::record::{Cause, Problem};

pub const ENGINES: [Engine; 11] = [
    arc_cae::ENGINE,
    arc_cfd::ENGINE,
    arc_dfm::ENGINE,
    arc_cam::ENGINE,
    arc_mbd::ENGINE,
    arc_eda::ENGINE,
    arc_dfa::ENGINE,
    arc_bom::ENGINE,
    arc_eco::ENGINE,
    arc_aec::ENGINE,
    arc_bim::ENGINE,
];

pub const ENGINE_HINTS: [&str; 14] = {
    let [cae, cfd, dfm, cam, mbd, eda, dfa, bom, eco, aec, bim] = ENGINES;
    [
        aec.hint,
        bim.hint,
        bom.hint,
        "cad",
        cae.hint,
        cam.hint,
        cfd.hint,
        dfa.hint,
        dfm.hint,
        arc_dossier::HINT,
        eco.hint,
        eda.hint,
        mbd.hint,
        "mesh",
    ]
};

pub(crate) fn ask() -> Ask {
    Ask {
        hints: &ENGINE_HINTS,
        ..Ask::default()
    }
}

pub(crate) struct Run {
    engine: Engine,
    result: Result<Answer, Fault>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum Shown<'r> {
    Answer(&'r Answer),
    Fault { fault: &'r Fault },
}

fn spot(design: &Design, path: &str, hint: &str) -> (String, usize) {
    let own = |node: &Node| node.facts.iter().find(|fact| fact.name == hint).cloned();
    let fact = design
        .root
        .walk()
        .find(|node| node.path == path)
        .and_then(own);
    if let Some(fact) = fact {
        return (fact.file, fact.line);
    }
    design.line(path).map_or_else(
        || (design.file.clone(), 1),
        |(file, line)| (file.to_owned(), line),
    )
}

fn size(value: f64) -> String {
    if value != 0.0 && value.abs() < 1e-3 {
        return format!("{value:.2e}");
    }
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn measured(value: f64, finding: &Finding) -> String {
    let gap = if finding.unit.is_empty() { "" } else { " " };
    format!("{}{gap}{}", size(value), finding.unit)
}

fn limit(finding: &Finding) -> String {
    format!(
        "{} {}",
        finding.sign.shown(),
        measured(finding.limit, finding)
    )
}

#[must_use]
pub(crate) fn run(design: &Design) -> Vec<Run> {
    ENGINES
        .into_iter()
        .filter(|engine| engine.asked(design))
        .map(|engine| Run {
            result: (engine.check)(design),
            engine,
        })
        .collect()
}

pub(crate) fn studies(design: &Design) -> Vec<Study> {
    let runs = run(design).into_iter().map(|run| Study {
        name: run.engine.name,
        result: run.result,
    });
    runs.collect()
}

pub(crate) fn problems(design: &Design, runs: &[Run], strays: &[Problem]) -> Vec<Problem> {
    let mut out = Vec::new();
    for Run { engine, result } in runs {
        let told = |fault: &Fault| {
            let (file, line) = spot(design, &fault.path, engine.hint);
            let mut strays = strays.iter();
            strays.any(|one| (&one.file, one.line) == (&file, line))
        };
        let mut add = |path: &str, message: String, fix: String| {
            let (file, line) = spot(design, path, engine.hint);
            out.push(Problem {
                cause: Cause::Engine,
                file,
                line,
                at: path.to_owned(),
                message,
                fix,
            });
        };
        match result {
            Err(fault) if told(fault) => {}
            Err(fault) => add(&fault.path, fault.message.clone(), fault.fix.clone()),
            Ok(answer) => {
                for finding in answer.findings.iter().filter(|finding| !finding.pass) {
                    add(
                        &finding.path,
                        format!(
                            "{} {}: {}, {}",
                            engine.hint,
                            finding.check,
                            finding.say,
                            measured(finding.value, finding)
                        ),
                        format!("needs {}", limit(finding)),
                    );
                }
            }
        }
    }
    out
}

pub(crate) fn show(design: &Design, runs: &[Run], out: &mut String) {
    for Run { engine, result } in runs {
        let Ok(answer) = result else {
            continue;
        };
        for finding in answer.findings.iter().filter(|finding| finding.pass) {
            let (file, line) = spot(design, &finding.path, engine.hint);
            out.line(format_args!(
                "{file}:{line} {}: {} {}: {}, {} {}",
                finding.path,
                engine.hint,
                finding.check,
                finding.say,
                measured(finding.value, finding),
                limit(finding)
            ));
        }
    }
}

pub(crate) fn skipped(runs: &[Run]) -> Vec<(String, String)> {
    let lines = runs
        .iter()
        .filter_map(|run| Some((run, run.result.as_ref().ok()?)));
    let lines = lines.flat_map(|(run, answer)| {
        let lines = answer.skipped.iter();
        lines.map(|line| (run.engine.hint.to_owned(), line.clone()))
    });
    lines.collect()
}

pub(crate) fn idle(runs: &[Run]) -> Vec<String> {
    ENGINES
        .iter()
        .filter(|engine| runs.iter().all(|run| run.engine.hint != engine.hint))
        .map(|engine| format!("{} ({})", engine.name, engine.hint))
        .collect()
}

pub(crate) fn limits(runs: &[Run]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for Run { engine, result } in runs {
        match result {
            Err(fault) => out.push(format!("{} {} no longer reads", fault.path, engine.hint)),
            Ok(answer) => {
                let broken = answer.findings.iter().filter(|finding| !finding.pass);
                out.extend(
                    broken.map(|finding| {
                        format!("{} {} {}", finding.path, engine.hint, finding.check)
                    }),
                );
            }
        }
    }
    out
}

pub(crate) fn keys(runs: &[Run]) -> BTreeMap<&'static str, Option<Shown<'_>>> {
    ENGINES
        .iter()
        .map(|engine| {
            let found = runs.iter().find(|run| run.engine.hint == engine.hint);
            let shown = found.map(|run| match &run.result {
                Ok(answer) => Shown::Answer(answer),
                Err(fault) => Shown::Fault { fault },
            });
            (engine.hint, shown)
        })
        .collect()
}

#[cfg(test)]
#[path = "engine.test.rs"]
mod tests;
