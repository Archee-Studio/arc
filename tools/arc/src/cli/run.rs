use std::io::Write as _;
use std::process::ExitCode;

use super::Stop;
use super::Verb;
use super::act;
use super::short::shorten;
use super::usage;
use crate::show::read;

const STACK: usize = 64 << 20;

fn path_or_text(arg: &str) -> String {
    if arg.contains(['"', '{', '|', '\n']) {
        arg.to_owned()
    } else {
        arc_syntax::slashed(arg).into_owned()
    }
}

pub fn run() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .map(|arg| path_or_text(&arg.to_string_lossy()))
        .collect();
    let cli = match usage::parse(&args) {
        Ok(cli) => cli,
        Err(code) => return code,
    };
    let verb = cli.brief();
    let judges = matches!(
        cli.verb,
        Some(
            Verb::Verify { .. }
                | Verb::Render { .. }
                | Verb::Fmt { .. }
                | Verb::Test(_)
                | Verb::Snapshot(_)
                | Verb::Gate(_)
                | Verb::Spec(_)
                | Verb::Breaking(_)
        )
    );
    let slice = match &cli.verb {
        Some(Verb::Read {
            filter,
            source: false,
            ..
        }) => filter.lines.clone(),
        _ => None,
    };
    let deep = std::thread::Builder::new().stack_size(STACK);
    let done = deep
        .spawn(|| act(cli))
        .map_err(|lost| Stop::Told(format!("{lost}\n")))
        .and_then(|running| {
            let lost = |_| Err(Stop::Told("arc stopped on a fault of its own\n".to_owned()));
            running.join().unwrap_or_else(lost)
        });
    let done = match (done, slice.as_deref()) {
        (Ok((text, ok)), Some(spec)) => read::slice_lines(&text, spec)
            .map(|text| (text, ok))
            .map_err(Stop::Told),
        (other, _) => other,
    };
    let (text, code) = match done {
        Ok((text, false)) if judges => (text, ExitCode::FAILURE),
        Ok((text, _)) => (text, ExitCode::SUCCESS),
        Err(Stop::Json(text)) => (text, ExitCode::from(2)),
        Err(Stop::Told(text)) => {
            let text = shorten(text, verb);
            let sent = std::io::stderr().write_all(text.as_bytes());
            return if sent.is_ok() {
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            };
        }
    };
    let text = shorten(text, verb);
    match std::io::stdout().write_all(text.as_bytes()) {
        Ok(()) => code,
        Err(_) => ExitCode::FAILURE,
    }
}
