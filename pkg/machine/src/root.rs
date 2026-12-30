use arc_compiler::eval::{EvalConfig, EvalError, EvaluatedPart, Program, eval_program};
use arc_compiler::syntax::{ItemKind, PartDecl, PartMember, Span, parse};

use crate::Reader;
use crate::error::MachineError;
use crate::text::snake;

const STEPS: usize = 10_000_000;

fn line_of(source: &str, start: u32) -> usize {
    let end = usize::try_from(start).unwrap_or(source.len());
    let breaks = source.bytes().take(end).filter(|byte| *byte == b'\n');
    breaks.count() + 1
}

fn refused(part: &PartDecl) -> Option<Span> {
    part.members.iter().find_map(|member| match member {
        PartMember::Unknown { span, .. } => Some(*span),
        _ => None,
    })
}

fn main_part(path: &str, source: &str) -> Result<String, MachineError> {
    let parsed = parse(source);
    if let Some(err) = parsed.errors.first() {
        return Err(MachineError::Syntax(format!("{path}: {err}")));
    }
    let parts: Vec<&PartDecl> = parsed
        .file
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Part(part) => Some(part),
            _ => None,
        })
        .collect();
    if let Some(span) = parts.iter().find_map(|part| refused(part)) {
        return Err(MachineError::Unsupported {
            file: path.to_owned(),
            line: line_of(source, span.start),
            message: "this member cannot be drawn yet".to_owned(),
        });
    }
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.strip_suffix(".arcl").unwrap_or(file);
    let named = parts.iter().find(|part| snake(&part.name) == stem);
    named
        .or_else(|| parts.last())
        .map(|part| part.name.clone())
        .ok_or_else(|| MachineError::Empty(path.to_owned()))
}

fn broken(part: &EvaluatedPart, read: Reader<'_>, out: &mut Vec<String>) {
    for rule in part.invariants.iter().filter(|rule| !rule.passed) {
        let line = read(&rule.file).map_or(1, |source| line_of(&source, rule.start));
        let say = rule.message.as_deref().unwrap_or("this rule must hold");
        out.push(format!("{}:{line}: {say} ({})", rule.file, part.path));
    }
    for child in part.children.values() {
        broken(child, read, out);
    }
}

fn text_of(file: &str, read: Reader<'_>) -> Option<String> {
    arc_std::text(file)
        .or_else(|| arc_std::norms::text(file))
        .map_or_else(|| read(file), |text| Some(text.into()))
}

pub(crate) fn program(path: &str, read: Reader<'_>) -> Result<Program, MachineError> {
    Program::load(path, &|file| text_of(file, read))
        .map_err(|err| MachineError::Design(format!("{path}: {err}")))
}

pub(crate) fn solve(path: &str, read: Reader<'_>) -> Result<EvaluatedPart, MachineError> {
    let find = |file: &str| text_of(file, read);
    let source = find(path).ok_or_else(|| MachineError::Missing(path.to_owned()))?;
    let name = main_part(path, &source)?;
    let config = EvalConfig {
        max_steps: STEPS,
        ..EvalConfig::default()
    };
    eval_program(path, &name, &[], &find, &config)
        .map_err(|err: EvalError| MachineError::Design(format!("{path}: {err}")))
}

pub(crate) fn evaluate(path: &str, read: Reader<'_>) -> Result<EvaluatedPart, MachineError> {
    let part = solve(path, read)?;
    let mut wrong = Vec::new();
    broken(&part, &|file| text_of(file, read), &mut wrong);
    wrong.sort();
    wrong.dedup();
    if wrong.is_empty() {
        Ok(part)
    } else {
        Err(MachineError::Design(wrong.join("\n")))
    }
}
