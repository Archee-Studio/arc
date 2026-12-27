use std::io::Write as _;

use super::Cli;
use super::Verb;
use crate::change;
use crate::lift;
use crate::show::brief;
use crate::show::look;

impl Cli {
    pub(super) fn brief(&self) -> Option<&'static str> {
        if self.full || self.summary || self.skill.is_some() || to_file() {
            return None;
        }
        if self.verb.as_ref().is_some_and(measured) {
            return None;
        }
        match self.verb.as_ref()? {
            Verb::Search { json, .. } => (!json).then_some("search"),
            Verb::Read {
                json,
                llm,
                examples,
                inspect,
                ..
            } => (!json && !llm && !examples && !inspect.sig).then_some("read"),
            Verb::Verify { json, policy, .. } => (!json && !policy.diagnostics).then_some("verify"),
            Verb::Render { batch, .. } => (!batch.json_summary).then_some("render"),
            Verb::Diff(args) => args.brief(),
            Verb::Init(_)
            | Verb::Breaking(_)
            | Verb::New(_)
            | Verb::Pack(_)
            | Verb::Test(_)
            | Verb::Snapshot(_)
            | Verb::Language(_)
            | Verb::Migrate(_)
            | Verb::Lsp
            | Verb::Mcp
            | Verb::Sig(_)
            | Verb::Fmt { .. }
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
            | Verb::Scan(_) => None,
        }
    }
}

fn measured(verb: &Verb) -> bool {
    match verb {
        Verb::Read { file, paths, .. } => {
            lift::drawn(file) && matches!(paths.as_slice(), [one] if one == look::SHEET)
        }
        Verb::Verify { file, rules, .. } => {
            lift::drawn(file) && rules.iter().any(|path| change::listed(path))
        }
        Verb::Render { change, .. } => change.iter().any(|path| change::listed(path)),
        _ => false,
    }
}

#[cfg(windows)]
fn to_file() -> bool {
    use std::os::windows::io::AsHandle as _;
    std::io::stdout()
        .as_handle()
        .try_clone_to_owned()
        .and_then(|handle| std::fs::File::from(handle).metadata())
        .is_ok_and(|meta| meta.is_file())
}

#[cfg(not(windows))]
fn to_file() -> bool {
    std::fs::metadata("/dev/stdout").is_ok_and(|meta| meta.is_file())
}

pub(super) fn shorten(text: String, verb: Option<&str>) -> String {
    let Some(verb) = verb else { return text };
    let short = brief::brief(text, verb);
    if let Some(told) = short.told {
        let _sent = std::io::stderr().write_all(told.as_bytes());
    }
    short.text
}
