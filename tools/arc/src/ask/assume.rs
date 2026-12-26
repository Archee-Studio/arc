use arc_design::{Assumption, Design};
use arc_rules::Verdict;
use arc_syntax::Lines as _;

pub(crate) fn list(design: &Design, verdicts: &[Verdict]) -> Vec<Assumption> {
    let tests: Vec<&[String]> = verdicts
        .iter()
        .map(|verdict| verdict.rests.as_slice())
        .collect();
    design.assumptions(&tests)
}

fn many(count: usize, word: &str) -> String {
    let tail = if count == 1 { "" } else { "s" };
    format!("{count} {word}{tail}")
}

pub(crate) fn show(
    design: &Design,
    verdicts: &[Verdict],
    assumptions: &[Assumption],
    out: &mut String,
) {
    if assumptions.is_empty() {
        return;
    }
    let checks = design.checks.iter().map(|check| (check.pass, &check.rests));
    let tests = verdicts.iter().map(|test| (test.pass, &test.rests));
    let (mut held, mut unsure) = (0, 0);
    for (_, rests) in checks.chain(tests).filter(|(pass, _)| *pass) {
        held += 1;
        unsure += usize::from(design.unsure(rests));
    }
    if unsure > 0 {
        let verb = if held == 1 { "passes" } else { "pass" };
        let word = if verdicts.is_empty() {
            many(held, "check")
        } else {
            format!("{held} checks and rule tests")
        };
        let rest = if unsure == 1 { "rests" } else { "rest" };
        out.line(format_args!(
            "{word} {verb}; {unsure} {rest} on assumptions"
        ));
    }
    out.line(format_args!(
        "assumptions in {}, heaviest first:",
        design.root.path
    ));
    for one in assumptions {
        let more = match one.paths.len() {
            0 | 1 => String::new(),
            count => format!(" (and {} more like it)", count - 1),
        };
        let path = one.paths.first().map_or("", String::as_str);
        let weight = if one.checks + one.values == 0 {
            "nothing rests on it".to_owned()
        } else {
            let verb = if one.checks + one.values == 1 {
                "rests"
            } else {
                "rest"
            };
            let checks = many(one.checks, "check");
            let values = many(one.values, "value");
            format!("{checks} and {values} {verb} on it")
        };
        out.line(format_args!("  {path} = {}{more}: {weight}", one.value));
        out.line(format_args!(
            "    \"{}\", {}:{}",
            one.reason, one.file, one.line
        ));
    }
}
