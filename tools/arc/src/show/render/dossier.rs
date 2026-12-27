use std::io::{Read as _, Write as _};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use arc_design::Design;
use arc_dossier::{Format, Inputs, Open};
use arc_solid::Body;
use clap::ValueEnum;

use super::faults;
use super::keep;
use super::parts;
use super::views;
use crate::Unchecked;
use crate::engine;
use crate::strength;

const TYPST: &str = "typst";
const WAIT: Duration = Duration::from_secs(300);
const NAP: Duration = Duration::from_millis(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Dossier {
    Pdf,
    Docx,
    Tex,
    Typ,
}

impl Dossier {
    pub(crate) const fn ending(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Tex => "tex",
            Self::Typ => "typ",
        }
    }

    const fn format(self) -> Format {
        match self {
            Self::Pdf | Self::Typ => Format::Typ,
            Self::Docx => Format::Docx,
            Self::Tex => Format::Tex,
        }
    }

    const fn about(self) -> &'static str {
        match self {
            Self::Typ => arc_dossier::NOTE,
            Self::Pdf => "the dossier, a design report, compiled by typst",
            Self::Docx => {
                "the dossier as a Word file: Word equations, SVG figures, contents filled when Word opens it"
            }
            Self::Tex => {
                "the dossier as LaTeX: `tectonic FILE.tex`, or `xelatex` twice, makes the PDF"
            }
        }
    }
}

fn finish(child: &mut Child) -> Result<Option<ExitStatus>, std::io::Error> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if start.elapsed() > WAIT {
            child.kill()?;
            child.wait()?;
            return Ok(None);
        }
        thread::sleep(NAP);
    }
}

fn typst(text: Vec<u8>, out: &str) -> Result<(), String> {
    let missing = |err: std::io::Error| {
        format!(
            "{TYPST} cannot be started: {err}\n    fix: install typst, or write `--dossier typ` and compile it where typst is\n"
        )
    };
    let mut child = Command::new(TYPST)
        .args(["compile", "-", out])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(missing)?;
    let stdin = child.stdin.take();
    let feed = thread::spawn(move || stdin.map(|mut stdin| stdin.write_all(&text)));
    let stderr = child.stderr.take();
    let told = thread::spawn(move || {
        let mut said = String::new();
        stderr.map(|mut stderr| stderr.read_to_string(&mut said).map(|_| said))
    });
    let status = finish(&mut child).map_err(missing)?;
    let fed = feed.join().ok().flatten().transpose();
    let said = told
        .join()
        .ok()
        .flatten()
        .and_then(Result::ok)
        .unwrap_or_default();
    match status {
        None => Err(format!(
            "{TYPST} took more than {} s and was stopped\n    fix: write `--dossier typ` and run `typst compile` on it\n",
            WAIT.as_secs()
        )),
        Some(status) if status.success() => Ok(()),
        Some(_) => Err(format!(
            "{TYPST} could not make {out}: {}{}\n    fix: write `--dossier typ` and run `typst compile` on it to see where\n",
            said.trim_end(),
            fed.err()
                .map_or_else(String::new, |err| format!(" ({err})"))
        )),
    }
}

const LISTED: usize = 12;

fn foreign(design: &Design) -> String {
    let found = arc_dossier::strange(design);
    if found.is_empty() {
        return String::new();
    }
    let more = match found.len().saturating_sub(LISTED) {
        0 => String::new(),
        many => format!(" and {many} more"),
    };
    let listed: Vec<&str> = found.iter().take(LISTED).map(String::as_str).collect();
    format!(
        "note: {} of your texts are not in the language of the report: {}{more}\n    fix: write each text in the language of the report; name a value with `let labels = {{ value_name = \"...\" }}` in its part\n",
        found.len(),
        listed.join("; ")
    )
}

fn easier(design: &Design) -> String {
    let found = arc_dossier::easier(design);
    if found.is_empty() {
        return String::new();
    }
    format!(
        "note: requirements this design lowers; say each as a decision with its price: {}\n    fix: try the next larger size first, and lower the requirement only if that costs more\n",
        found.join("; ")
    )
}

pub(super) fn write(
    file: &str,
    dossier: Dossier,
    (design, bodies): (&Design, &[Body]),
    out: &str,
) -> Result<String, String> {
    let bytes = source(file, dossier, design, bodies)?;
    if dossier == Dossier::Pdf {
        super::ensure_parent(out).map_err(|err| format!("{out} cannot be written: {err}\n"))?;
        typst(bytes, out)?;
    } else {
        keep(out, &bytes).map_err(|err| format!("{out} cannot be written: {err}\n"))?;
    }
    Ok(format!(
        "{out}  {}\n{}{}",
        dossier.about(),
        foreign(design),
        easier(design)
    ))
}

pub(crate) fn source(
    file: &str,
    dossier: Dossier,
    design: &Design,
    bodies: &[Body],
) -> Result<Vec<u8>, String> {
    let sheets = parts::sheets(&design.root, bodies);
    let open = strength::open(design).into_iter();
    let open = open.map(|Unchecked { name, why, .. }| Open { name, why });
    let inputs = Inputs {
        file,
        design,
        bodies,
        sheets: &sheets,
        studies: &engine::studies(design),
        open: &open.collect::<Vec<_>>(),
        faults: &faults(design),
        views: &views::views(design),
    };
    arc_dossier::dossier(&inputs, dossier.format())
        .map_err(|fault| format!("{}\n    fix: {}\n", fault.message, fault.fix))
}
