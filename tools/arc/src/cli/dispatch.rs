mod own;
pub(super) mod params;
mod paths;
mod recipes;
use paths::normalize_design_paths;
#[cfg(test)]
pub(super) use paths::resolve_design_path;
use recipes::{QUICK_RECIPES, cap_summary_lines, summarize_skill, trim_vec, with_top_recipes};

use super::Cli;
use super::Verb;
use super::init;
use super::render;
use super::verify;
use crate::Outcome;
use crate::cost;
use crate::folder::outline;
use crate::help::card;
use crate::help::guide;
use crate::help::kit;
use crate::help::search;
use crate::lift;
use crate::lsp;
use crate::show::read;
use crate::show::read::{Fail, Format, Pick, Prose, Tell, Wish};
use crate::tune::diff;
use crate::verify::Detail;
pub(super) enum Stop {
    Told(String),
    Json(String),
}

impl From<String> for Stop {
    fn from(text: String) -> Self {
        Self::Told(text)
    }
}

impl From<Fail> for Stop {
    fn from(fail: Fail) -> Self {
        match fail {
            Fail::Told(text) => Self::Told(text),
            Fail::Json(text) => Self::Json(text),
        }
    }
}

fn folder(verb: &Verb) -> Option<Outcome> {
    let Verb::Read {
        file,
        paths,
        json,
        card: false,
        cost: None,
        steps: false,
        inspect,
        ..
    } = verb
    else {
        return None;
    };
    let plain = paths.is_empty() && !inspect.sig && inspect.impact.is_none();
    let library = file == "std" || file == "rules";
    if !plain || library || !std::path::Path::new(file).is_dir() {
        return None;
    }
    let say = if *json { outline::json } else { outline::text };
    Some(say(file))
}

fn dx(verb: &Verb) -> Option<Result<(String, bool), Stop>> {
    match verb {
        Verb::Verify {
            file, policy, json, ..
        } if policy.audit && !lift::drawn(file) => {
            let fmt = if *json {
                crate::verify::AuditFormat::Json
            } else {
                crate::verify::AuditFormat::Text
            };
            let gate = if policy.strict {
                crate::verify::AuditGate::Strict
            } else {
                crate::verify::AuditGate::Normal
            };
            Some(crate::verify::audit_with_policy(file, fmt, gate).map_err(Stop::from))
        }
        Verb::Sig(args) => {
            let say = if args.json {
                crate::show::sig::json
            } else {
                crate::show::sig::text
            };
            Some(say(&args.path, args.filter.as_deref()).map_err(Stop::from))
        }
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SummaryMode {
    Normal,
    Summary,
}

fn run_read_query(verb: Verb, mode: SummaryMode, prose: Prose) -> Result<(String, bool), Stop> {
    let Verb::Read {
        file,
        paths,
        json,
        deep,
        why,
        filter,
        params,
        ..
    } = verb
    else {
        return Err(Stop::Told("expected read command\n".to_owned()));
    };
    let summary = mode == SummaryMode::Summary;
    let format = if json {
        Format::Json
    } else if summary && !filter.toon {
        Format::Compact
    } else {
        filter.format()
    };
    let fields = trim_vec(filter.fields);
    let names = trim_vec(filter.names);
    let like = trim_vec(filter.like);
    let pick = Pick {
        fields: &fields,
        names: &names,
        like: &like,
        format,
    };
    let wish = Wish {
        deep: deep || summary || filter.compact || !names.is_empty() || !like.is_empty(),
        hidden: deep,
        why: why || pick.why(),
        prose,
    };
    let resolved = params::resolve(params.as_deref())?;
    let (text, ok) = read::query(
        &file,
        &paths,
        wish,
        pick,
        resolved.as_ref().map(params::ResolvedParams::as_str),
    )?;
    let out = if summary && format != Format::Json && prose != Prose::Show {
        cap_summary_lines(text)
    } else {
        text
    };
    Ok((out, ok))
}

fn drawn_policy_error(verb: &Verb) -> bool {
    matches!(
        verb,
        Verb::Verify { file, policy, .. }
            if lift::drawn(file)
                && (policy.strict
                    || policy.strict_rules
                    || policy.deny_deprecated
                    || policy.prove
                    || policy.brief
                    || policy.audit)
    )
}

fn is_sig_read(verb: &Verb, mode: SummaryMode) -> bool {
    match verb {
        Verb::Read { inspect, .. } if inspect.sig => true,
        Verb::Read {
            file,
            paths,
            why: false,
            since: None,
            json: false,
            deep: false,
            source: false,
            card: false,
            llm: false,
            examples: false,
            kit: false,
            out: None,
            steps: false,
            cost: None,
            filter,
            inspect,
            ..
        } => {
            mode == SummaryMode::Summary
                && paths.is_empty()
                && inspect.impact.is_none()
                && !filter.any_filter()
                && (card::library(file) || matches!(file.as_str(), "std" | "rules" | "std/rules"))
        }
        _ => false,
    }
}

fn run_sig_read(verb: &Verb) -> Result<(String, bool), Stop> {
    let Verb::Read { file, json, .. } = verb else {
        return Err(Stop::Told("expected read command\n".to_owned()));
    };
    Ok((if *json {
        read::sig_json
    } else {
        read::sig_text
    })(file)?)
}

fn is_read_query(verb: &Verb, mode: SummaryMode) -> bool {
    matches!(
        verb,
        Verb::Read {
            since: None,
            source: false,
            card: false,
            json,
            deep,
            filter,
            ..
        } if *json || *deep || filter.any_filter() || mode == SummaryMode::Summary
    )
}

fn is_summary_verify(verb: &Verb) -> bool {
    matches!(
        verb,
        Verb::Verify {
            file,
            policy,
            drawing: None,
            against: None,
            score: false,
            sweep: None,
            solve: None,
            fix: false,
            fast: false,
            only,
            to,
            out: None,
            cert: None,
            m6_patch: false,
            ..
        } if !lift::drawn(file)
            && !std::path::Path::new(file).is_dir()
            && !policy.diagnostics
            && !policy.audit
            && only.is_empty()
            && to.is_empty()
    )
}

fn direct(slot: &mut Option<Verb>) -> Option<Result<(String, bool), Stop>> {
    let verb = slot.take()?;
    let done = match verb {
        Verb::Fmt(args) => super::fmt::run(args).map_err(Stop::from),
        Verb::Check(args) => super::check_agent::run(args).map_err(Stop::from),
        Verb::Gate(args) => super::gate::run(args).map_err(Stop::from),
        Verb::Spec(args) => super::gate::run_spec(args).map_err(Stop::from),
        Verb::Fix(args) => super::fix::run(args).map_err(Stop::from),
        Verb::Doc(args) => super::doctest::run(args).map_err(Stop::from),
        Verb::Card(args) if args.llm => Ok((with_top_recipes(card::llm()), true)),
        Verb::Card(args) if args.examples => Ok((card::examples(), true)),
        Verb::Card(args) => {
            let target = args.file.as_deref().unwrap_or("std");
            if target == "std" && args.paths.is_empty() {
                Ok((card::overview(), true))
            } else {
                card::card_view(target, &args.paths, &[]).map_err(Stop::from)
            }
        }
        Verb::Explain(args) => super::explain::run(args).map_err(Stop::from),
        Verb::Eval(args) => super::eval::run(args).map_err(Stop::from),
        Verb::Patch(args) => super::patch::run(args).map_err(Stop::from),
        Verb::Query(args) => super::query::run(args).map_err(Stop::from),
        Verb::Holes(args) => super::query::run_holes(args).map_err(Stop::from),
        Verb::Trace(args) => super::query::run_trace(args).map_err(Stop::from),
        Verb::Inspect(args) => super::inspect::run(args).map_err(Stop::from),
        Verb::Pick(args) => super::pick::run(args).map_err(Stop::from),
        Verb::Scan(args) => super::scan::run(args).map_err(Stop::from),
        Verb::Read { file, .. } if let Some(why) = lift::closed(&file) => Err(Stop::from(why)),
        Verb::Read { file, json, .. } if super::inspect::is_step(&file) => {
            let output = if json {
                super::inspect::Output::Json
            } else {
                super::inspect::Output::Text
            };
            super::inspect::run(super::inspect::Args::of(file, output)).map_err(Stop::from)
        }
        Verb::Read {
            file, json, out, ..
        } if lift::scanned(&file) => lift::scan(
            &file,
            if json {
                lift::Way::Json
            } else {
                lift::Way::Text
            },
            out.as_deref(),
        )
        .map_err(Stop::from),
        Verb::Read {
            file, json, out, ..
        } if lift::simulated(&file) => lift::simulation(
            &file,
            if json {
                lift::Way::Json
            } else {
                lift::Way::Text
            },
            out.as_deref(),
        )
        .map_err(Stop::from),
        other => {
            *slot = Some(other);
            return None;
        }
    };
    Some(done)
}

pub(super) fn act(mut cli: Cli) -> Result<(String, bool), Stop> {
    normalize_design_paths(&mut cli.verb);
    if let Some(told) = cli.verb.as_ref().and_then(folder) {
        return Ok(told?);
    }
    if let Some(done) = cli.verb.as_ref().and_then(dx) {
        return done;
    }
    if cli.verb.as_ref().is_some_and(drawn_policy_error) {
        return Err(Stop::Told(
            "Verification policies require Arc source.\n".into(),
        ));
    }
    let summary_mode = if cli.summary {
        SummaryMode::Summary
    } else {
        SummaryMode::Normal
    };
    let prose = if cli.full { Prose::Show } else { Prose::Hide };
    if let Some(done) = direct(&mut cli.verb) {
        return done;
    }
    match cli.verb {
        Some(ref verb) if cli.summary && is_summary_verify(verb) => {
            let Verb::Verify {
                file,
                rules,
                part,
                params,
                policy,
                json,
                ..
            } = verb
            else {
                return Err(Stop::Told("expected verify command\n".to_owned()));
            };
            Ok(super::check_agent::run_request(
                &super::check_agent::Request {
                    file,
                    part: part.as_deref(),
                    params: params.as_deref(),
                    rules,
                    json: *json,
                    policy: *policy,
                },
            )?)
        }
        Some(verb) if matches!(&verb, Verb::Verify { fast: true, .. }) => {
            let detail = if cli.full { Detail::Full } else { Detail::Slim };
            verify::fast(verb, detail)
        }
        Some(verb) if matches!(&verb, Verb::Verify { file, solve: Some(_), .. } if !lift::drawn(file)) => {
            verify::solved(verb)
        }
        Some(verb) if matches!(&verb, Verb::Verify { file, sweep: Some(_), .. } if !lift::drawn(file)) => {
            verify::swept(verb)
        }
        Some(verb) if matches!(&verb, Verb::Verify { file, json, policy, .. } if (*json || policy.diagnostics) && !lift::drawn(file)) =>
        {
            let detail = if cli.full { Detail::Full } else { Detail::Slim };
            verify::json(verb, detail)
        }
        Some(Verb::Read {
            file, json, out, ..
        }) if lift::is_pcb(&file) => {
            let way = if json {
                lift::Way::Json
            } else {
                lift::Way::Text
            };
            Ok(lift::read_pcb(&file, way, out.as_deref())?)
        }
        Some(Verb::Read {
            file,
            cost: Some(prices),
            json,
            ..
        }) => {
            let say = if json { cost::json } else { cost::text };
            Ok((say(&file, &prices)?, true))
        }
        Some(ref verb) if is_sig_read(verb, summary_mode) => run_sig_read(verb),
        Some(Verb::Read {
            file,
            inspect:
                read::InspectArgs {
                    impact: Some(target),
                    ..
                },
            json,
            ..
        }) => Ok((if json {
            read::impact_json
        } else {
            read::impact_text
        })(&file, &target)?),
        Some(Verb::Read {
            file,
            steps: true,
            json,
            ..
        }) => {
            let say = if json { read::steps_json } else { read::steps };
            Ok((say(&file)?, true))
        }
        Some(verb) if is_read_query(&verb, summary_mode) => {
            run_read_query(verb, summary_mode, prose)
        }
        _ => Ok(plain(cli)?),
    }
}

fn non_library_source_err(file: &str) -> String {
    format!(
        "--source is for a library file such as std/worm.arcl; `{file}` is not one\n    fix: use the read tool to inspect workspace files, or omit --source to read solved values\n"
    )
}

fn plain(cli: Cli) -> Outcome {
    if let Some(words) = cli.skill {
        let whole = if cli.full {
            guide::Whole::All
        } else {
            guide::Whole::Main
        };
        return guide::skill(&words, whole).map(|text| {
            let out = if cli.summary {
                summarize_skill(&words, &text)
            } else if words.is_empty() || words.first().is_some_and(|w| w == "quick") {
                format!("{QUICK_RECIPES}\n{text}")
            } else {
                text
            };
            (out, true)
        });
    }
    match cli.verb {
        Some(Verb::Search {
            idiom: Some(topic),
            json,
            ..
        }) => {
            let format = if json {
                super::search::IdiomFormat::Json
            } else {
                super::search::IdiomFormat::Text
            };
            super::search::idiom(&topic, format)
        }
        Some(Verb::Search { words, json: true, .. }) => {
            search::search(&words).and_then(|(text, good)| Ok((super::search::json(&text)?, good)))
        }
        Some(Verb::Search { words, limit, .. }) => {
            search::search(&words).map(|(text, good)| (search::limited(text, limit), good))
        }
        Some(Verb::Read {
            file,
            paths,
            why,
            since,
            out,
            source,
            card: card_flag,
            llm,
            examples,
            kit,
            filter,
            params,
            layout,
            ..
        }) => match since {
            None if card_flag && llm => Ok((with_top_recipes(card::llm()), true)),
            None if card_flag && examples => Ok((card::examples(), true)),
            None if card_flag => card::card_view(&file, &paths, &filter.like),
            None if kit => kit::kit(&file, &paths),
            None if file == "std" && paths.is_empty() => Ok((card::index(), true)),
            None if card::library(&file) && source => {
                let mode = if cli.full {
                    card::SourceMode::Full
                } else {
                    card::SourceMode::Index
                };
                let ask = card::SourceAsk {
                    mode,
                    lines: filter.lines.as_deref(),
                    like: &filter.like,
                };
                card::source(&file, &paths, &ask)
            }
            None if card::library(&file) => card::cards(&file, &paths),
            None if file.starts_with("std/") => Err(card::missing_library(&file)),
            _ if source => own::source(&file, filter.lines.as_deref(), &filter.like)
                .unwrap_or_else(|| Err(non_library_source_err(&file))),
            _ if lift::drawn(&file) && !paths.is_empty() => {
                lift::asks(&file, &paths, layout.as_deref(), cli.full.then_some(usize::MAX))
            }
            _ if layout.is_some() => Err(
                "--layout goes with a path in a drawing, such as `views` or `sheet`\n    fix: `arc read DRAWING.dxf views --layout NAME`\n"
                    .to_owned(),
            ),
            _ if lift::drawn(&file) => lift::lift(&file, out.as_deref()),
            _ if out.is_some() => Err(
                "-o writes the text of a .dxf or .dwg drawing; this file is not one\n".to_owned(),
            ),
            Some(old) => diff::diff(&old, &file, &paths),
            None => {
                let resolved = params::resolve(params.as_deref())?;
                read::read(
                    &file,
                    &paths,
                    if why { Tell::Why } else { Tell::Value },
                    resolved.as_ref().map(params::ResolvedParams::as_str),
                    if cli.full { Prose::Show } else { Prose::Hide },
                )
            }
        },
        Some(verb @ Verb::Verify { .. }) => {
            let detail = if cli.full { Detail::Full } else { Detail::Slim };
            verify::plain(verb, detail)
        }
        Some(verb @ Verb::Render { .. }) => render::drawing(verb),
        Some(Verb::Init(args)) => init::run(args),
        Some(Verb::New(args)) => super::new::run(args),
        Some(Verb::Pack(args)) => super::pack::run(args),
        Some(Verb::Test(args)) => super::test::run(args),
        Some(Verb::Snapshot(args)) => super::snapshot::run(args),
        Some(Verb::Diff(args)) => super::diff::run(args),
        Some(Verb::Breaking(args)) => super::breaking::run(args),
        Some(Verb::Migrate(args)) => Ok((
            crate::verify::migrate(&args.file, &args.rules, args.migration)?,
            true,
        )),
        Some(Verb::Language(args)) => super::language::run(args),
        Some(
            Verb::Sig(_)
            | Verb::Fmt(_)
            | Verb::Check(_)
            | Verb::Gate(_)
            | Verb::Spec(_)
            | Verb::Fix(_)
            | Verb::Doc(_)
            | Verb::Card(_)
            | Verb::Explain(_)
            | Verb::Eval(_)
            | Verb::Patch(_)
            | Verb::Query(_)
            | Verb::Holes(_)
            | Verb::Trace(_)
            | Verb::Inspect(_)
            | Verb::Pick(_)
            | Verb::Scan(_),
        ) => Err("command should have been dispatched\n".to_owned()),
        Some(Verb::Mcp) => super::mcp::serve(),
        Some(Verb::Lsp) => lsp::serve(),
        None => Err("give a command, or run `arc --help`\n".to_owned()),
    }
}

#[cfg(test)]
#[path = "dispatch.test.rs"]
mod tests;
