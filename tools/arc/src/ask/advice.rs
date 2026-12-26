use arc_design::Lever;
use arc_syntax::Lines as _;

use crate::failure::{Answer, Failure};
use crate::tune::lever::{REACH, Remedy};

const SHOWN: usize = 5;
const INPUTS: usize = 4;
const WAYS: usize = 2;

fn short<'p>(path: &'p str, root: &str) -> &'p str {
    let rest = path
        .strip_prefix(root)
        .and_then(|rest| rest.strip_prefix('.'));
    rest.unwrap_or(path)
}

fn some(items: &[String], most: usize, gap: &str) -> String {
    let shown: Vec<&str> = items.iter().take(most).map(String::as_str).collect();
    match items.len().saturating_sub(most) {
        0 => shown.join(gap),
        more => format!("{} and {more} more", shown.join(gap)),
    }
}

fn input(lever: &Lever, root: &str) -> String {
    let path = lever.paths.first().map_or("", |path| short(path, root));
    let more = match lever.paths.len() {
        0 | 1 => String::new(),
        count => format!(" (and {} more like it)", count - 1),
    };
    let origin = lever.origin.as_ref().map_or_else(String::new, |origin| {
        format!(", {} \"{}\"", origin.basis.text(), origin.reason)
    });
    format!("{path} = {}{more}{origin}", lever.value)
}

fn moves(way: &Remedy, root: &str) -> String {
    let moves = way.moves.iter().map(|one| {
        let origin = one.basis.map_or("", |basis| basis.text());
        let gap = if origin.is_empty() { "" } else { ", " };
        format!(
            "{} = {} (now {}{gap}{origin})",
            short(&one.path, root),
            one.to,
            one.from
        )
    });
    moves.collect::<Vec<_>>().join(" with ")
}

fn quoted(texts: &[String]) -> String {
    let texts: Vec<String> = texts.iter().map(|text| format!("`{text}`")).collect();
    some(&texts, 3, ", ")
}

fn clean(way: &Remedy, root: &str) -> String {
    let rest = match way.still_failing {
        0 => "every other check holds there".to_owned(),
        1 => "no other check breaks, 1 still fails".to_owned(),
        many => format!("no other check breaks, {many} still fail"),
    };
    let shape = if way.shape_checked {
        ""
    } else {
        "; clashes and engines not tried there"
    };
    format!("{}; {rest}{shape}", moves(way, root))
}

fn breaking(ways: &[Remedy], root: &str) -> String {
    let ways = ways.iter().filter(|way| !way.clean()).map(|way| {
        let found = quoted(&way.breaks);
        format!("{} breaks {found}", moves(way, root))
    });
    some(&ways.collect::<Vec<_>>(), 3, "; ")
}

fn solve_target<'a>(failure_file: &'a str, entry: &'a str) -> &'a str {
    if !entry.is_empty() && (failure_file.is_empty() || failure_file.starts_with("std/")) {
        entry
    } else {
        failure_file
    }
}

fn solve_hint(file: &str, entry: &str, root: &str, inputs: &[Lever]) -> Option<String> {
    let lever = inputs.iter().find(|one| one.free())?;
    let param = lever.paths.first().map(|path| short(path, root))?;
    if param.is_empty() {
        return None;
    }
    let target = solve_target(file, entry);
    Some(format!(
        "    try `arc verify {target} --solve \"{param}=<lo>..<hi>\"` to find a feasible range"
    ))
}

fn advise(failure: &Failure, root: &str, entry: &str, out: &mut String) {
    let inputs: Vec<String> = failure.inputs.iter().map(|one| input(one, root)).collect();
    let off = failure.gap.as_ref();
    let off = off.map_or_else(String::new, |gap| format!("off by {}; ", gap.gap));
    if inputs.is_empty() {
        out.line(format_args!(
            "    {off}rests on no number with a name, so no way out was searched"
        ));
        return;
    }
    out.line(format_args!(
        "    {off}rests on {}",
        some(&inputs, INPUTS, "; ")
    ));
    let good = failure.ways.iter().filter(|way| way.clean());
    for way in good.take(WAYS) {
        out.line(format_args!("    way out: {}", clean(way, root)));
    }
    let free = failure.inputs.iter().filter(|lever| lever.free()).count();
    if failure.answer != Answer::WayOut {
        if failure.ways.iter().any(|way| !way.clean()) {
            out.line(format_args!("    tried: {}", breaking(&failure.ways, root)));
        }
        match &failure.conflict {
            _ if free == 0 => out.line(format_args!(
                "    no input here is yours to move: each one is given or measured"
            )),
            Some(conflict) if conflict.proven => out.line(format_args!(
                "    cannot hold together while the given and measured values stay: {}",
                quoted(&conflict.checks)
            )),
            found => {
                let count = failure.designs_tried;
                if failure.answer == Answer::Stopped {
                    out.line(format_args!(
                        "    no way out found before the time limit, {count} designs tried"
                    ));
                } else {
                    out.line(format_args!(
                        "    no way out found from 1/{REACH} to {REACH} times each input, one or two at a time, {count} designs tried"
                    ));
                }
                if let Some(hint) = solve_hint(&failure.file, entry, root, &failure.inputs) {
                    out.line(format_args!("{hint}"));
                }
                if let Some(conflict) = found {
                    out.line(format_args!(
                        "    these pull against each other: {}",
                        quoted(&conflict.checks)
                    ));
                }
            }
        }
    }
    let asks = failure.needs_agreement.iter().filter(|way| way.clean());
    if failure.answer != Answer::WayOut {
        for way in asks.take(WAYS) {
            let shown = clean(way, root);
            out.line(format_args!("    needs the customer's agreement: {shown}"));
        }
    }
    let blocked = breaking(&failure.needs_agreement, root);
    if !blocked.is_empty() {
        out.line(format_args!("    leave as they are: {blocked}"));
    }
}

pub(crate) fn show(failures: &[Failure], root: &str, entry: &str, out: &mut String) {
    for (index, failure) in failures.iter().enumerate() {
        let say = failure.say.as_deref().unwrap_or("this fails");
        let more = match failure.also.len() {
            0 => String::new(),
            more => format!(" (and {more} more like it)"),
        };
        out.line(format_args!(
            "{}:{} {}{more}: {say}",
            failure.file, failure.line, failure.at
        ));
        out.line(format_args!("    needs {}", failure.detail));
        if index < SHOWN {
            advise(failure, root, entry, out);
        }
    }
    if failures.len() > SHOWN {
        out.line(format_args!(
            "{} more failures are shown without a way out; see `failures` in --json, or mend the first ones and run again",
            failures.len() - SHOWN
        ));
    }
}

#[cfg(test)]
#[path = "advice.test.rs"]
mod tests;
