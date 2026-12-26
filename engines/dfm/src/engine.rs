use arc_design::{Answer, Design, Engine, Fault, Finding, Node, Sign, bodies};
use arc_solid::Shape;

use crate::analyze::analyze;
use crate::design::{HINT, fault, made_here, shop, shopped};
use crate::error::AnalyzeError;
use crate::finding::{Limit, RuleId, Status, Unit};
use crate::fit::fit;
use crate::geometry::ArcPart;
use crate::limits::Limits;
use crate::profile::Profile;
use crate::shop::{Known, Shop, thresholds};

const OUTLINE: [RuleId; 4] = [
    RuleId::WallThickness,
    RuleId::InternalFillet,
    RuleId::DraftAngle,
    RuleId::Undercut,
];
const PULL: [f64; 3] = [0.0, 0.0, 1.0];

pub const ENGINE: Engine = Engine {
    name: "making",
    hint: HINT,
    words: crate::words::WORDS,
    check,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Judged {
    pub findings: Vec<crate::Finding>,
    pub skipped: Vec<String>,
}

pub fn judge(node: &Node, shop: &Shop) -> Result<Judged, AnalyzeError> {
    let Some(process) = shop.process else {
        return Ok(Judged {
            findings: Vec::new(),
            skipped: vec![
                "the shop names no process, so walls, corners, holes and bends are not judged"
                    .to_owned(),
            ],
        });
    };
    let part = ArcPart::from_node(node);
    let mut judged = part.to_part();
    judged.holes.extend(part.side_holes(PULL));
    let Known { thresholds, left } = thresholds(shop, process, Limits::shipped()?, &judged);
    let material = shop.material.clone().unwrap_or_default();
    let profile = Profile::new(shop.called(), process, material, thresholds);
    let mut findings = analyze(&judged, &profile)?;
    findings.retain(|found| left.iter().all(|(rule, _)| *rule != found.rule));
    let skipped = left.into_iter().filter(|(_, why)| !why.is_empty());
    Ok(Judged {
        findings,
        skipped: skipped
            .map(|(rule, why)| format!("{rule}: {why}"))
            .collect(),
    })
}

fn fits(node: &Node) -> Vec<String> {
    let facts = made_here(node).flat_map(|inner| inner.facts.iter().map(move |fact| (inner, fact)));
    facts
        .filter_map(|(inner, fact)| {
            let fit = fact.value.number()?.fit.as_ref()?;
            Some(format!("{}.{} {fit}", inner.path, fact.name))
        })
        .collect()
}

fn held(node: &Node, shop: &Shop) -> Option<String> {
    let held = shop.tolerance?;
    let fits = fits(node);
    let asked = if fits.is_empty() {
        "the tolerances on its sheet".to_owned()
    } else {
        fits.join(", ")
    };
    Some(format!(
        "{} holds {held} mm; compare it yourself with {asked}",
        shop.called()
    ))
}

fn told(found: crate::Finding, path: &str) -> Finding {
    Finding {
        path: path.to_owned(),
        check: found.rule.id().to_owned(),
        value: found.measured,
        sign: match found.limit {
            Limit::AtLeast(_) => Sign::Least,
            Limit::AtMost(_) => Sign::Most,
        },
        limit: found.limit.value(),
        unit: match found.unit {
            Unit::Ratio => "",
            unit => unit.symbol(),
        },
        pass: found.status == Status::Pass,
        say: found.detail,
    }
}

fn curved(node: &Node) -> bool {
    let mut pieces = made_here(node).flat_map(|inner| &inner.pieces);
    pieces.any(|piece| {
        let (Shape::Extrude { outline, .. } | Shape::Turn { outline, .. }) = &piece.shape;
        !piece.cut && outline.vertices.iter().any(|vertex| vertex.bulge != 0.0)
    })
}

fn refuse(path: &str, message: String) -> Fault {
    Fault {
        path: path.to_owned(),
        message,
        fix: "correct dfm.shop: size, process, materials, tool_radius and the rest are optional, and sizes are lengths"
            .to_owned(),
    }
}

fn check(design: &Design) -> Result<Answer, Fault> {
    if let Some(fault) = design.root.walk().find_map(fault) {
        return Err(fault);
    }
    let mut answer = Answer::default();
    for node in design.root.walk() {
        let Some(shop) = shop(node).map_err(|message| refuse(&node.path, message))? else {
            continue;
        };
        let Judged { findings, skipped } =
            judge(node, &shop).map_err(|error| refuse(&node.path, error.to_string()))?;
        let named = skipped.into_iter().chain(held(node, &shop));
        answer
            .skipped
            .extend(named.map(|why| format!("{}: {why}", node.path)));
        let curved = curved(node);
        if curved {
            answer.skipped.push(format!(
                "{} has a curved outline, so its walls, inside corners, draft and undercuts are not judged",
                node.path
            ));
        }
        answer.findings.extend(
            findings
                .into_iter()
                .filter(|found| !(curved && OUTLINE.contains(&found.rule)))
                .map(|found| told(found, &node.path)),
        );
    }
    if design.root.walk().any(shopped) {
        let path = &design.root.path;
        let bodies = bodies(&design.root).map_err(|(message, fix)| Fault {
            path: path.clone(),
            message,
            fix,
        })?;
        fit(&design.root, &bodies, &mut answer).map_err(|message| refuse(path, message))?;
    }
    if answer == Answer::default() {
        answer
            .skipped
            .push("no dfm.shop says which process and material to judge by".to_owned());
    }
    Ok(answer)
}
