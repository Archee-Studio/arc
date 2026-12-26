use arc_design::Design;
use arc_lsp::{Host, Trouble};
use arc_solid::Body;

use crate::body::clash::look;
use crate::engine::run;
use crate::folder::record::{Cause, faults};
use crate::gap::stray::words;
use crate::help::words::HINTS;

fn deep(design: &Design, bodies: &[Body]) -> Vec<Trouble> {
    let mut seen = look(design, bodies);
    let notes = std::mem::take(&mut seen.notes);
    let found = faults(
        (&design.file, &run(design), &words(design)),
        design,
        bodies,
        &seen,
    );
    let found = found.into_iter();
    let found = found.filter(|problem| problem.cause != Cause::Check);
    let mut out: Vec<Trouble> = found
        .map(|problem| Trouble {
            file: problem.file,
            line: problem.line,
            message: problem.message,
            fix: problem.fix,
            note: false,
        })
        .collect();
    out.extend(notes.into_iter().map(|note| Trouble {
        file: note.file,
        line: note.line,
        message: format!("{}: {}", note.at, note.message),
        fix: note.fix.to_owned(),
        note: true,
    }));
    out
}

#[must_use]
pub fn host() -> Host {
    let home = std::env::home_dir().unwrap_or_else(std::env::temp_dir);
    let shelf = home
        .join(".cache/arc")
        .join(arc_syntax::VERSION)
        .join("std");
    Host {
        hints: HINTS,
        deep,
        shelf,
    }
}

pub(crate) fn serve() -> crate::Outcome {
    arc_lsp::run(&host())
        .map(|()| (String::new(), true))
        .map_err(|lost| format!("{lost}\n"))
}
