use crate::check::error::CheckError;
use crate::check::typeck::inputs::taught;
use crate::eval::{EvalConfig, Reader, Traced, trace_program};
use crate::syntax::{Expr, File, ItemKind, PartDecl, PartMember, Span, parse};

const STEPS: usize = 10_000_000;

fn parts(file: &File) -> impl Iterator<Item = &PartDecl> {
    file.items.iter().filter_map(|item| match &item.kind {
        ItemKind::Part(part) => Some(part),
        _ => None,
    })
}

fn plain(name: &str) -> String {
    name.chars().filter(|one| *one != '_').collect::<String>().to_lowercase()
}

fn main_part<'f>(path: &str, file: &'f File) -> Option<&'f PartDecl> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let stem = plain(name.strip_suffix(".arcl").unwrap_or(name));
    let named = parts(file).find(|part| plain(&part.name) == stem);
    named.or_else(|| parts(file).last())
}

fn line_of(source: &str, start: u32) -> u32 {
    Span::new(start, start).line_col(source).0
}

fn alone(part: &PartDecl) -> bool {
    part.needs.is_none() && part.params.iter().all(|param| param.default.is_some())
}

#[must_use]
pub fn stands_alone(path: &str, source: &str) -> bool {
    let parsed = parse(source);
    parsed.errors.is_empty() && main_part(path, &parsed.file).is_some_and(alone)
}

pub fn worked(path: &str, read: Reader<'_>) -> Vec<CheckError> {
    let Some(source) = read(path) else {
        return Vec::new();
    };
    let file = parse(&source).file;
    let main = main_part(path, &file).filter(|part| alone(part));
    main.map_or_else(Vec::new, |part| worked_part(path, &source, &file, part, read))
}

fn worked_part(path: &str, source: &str, file: &File, part: &PartDecl, read: Reader<'_>) -> Vec<CheckError> {
    let config = EvalConfig {
        max_steps: STEPS,
        ..EvalConfig::default()
    };
    let told = |message: String, at: &str, start: u32| {
        if at == path {
            return taught(message, Span::new(start, start));
        }
        let line = read(at).map_or(1, |source| line_of(&source, start));
        let span = place_in(file, part, source, &message);
        taught(format!("{message}; the rule is at {at}:{line}"), span)
    };
    let whole = match trace_program(path, &part.name, read, &config) {
        Ok(whole) => whole,
        Err(traced) => {
            let Traced { error, own, inner } = *traced;
            let away = inner.filter(|(file, _)| file != path).map(|(file, span)| {
                let line = read(&file).map_or(1, |source| line_of(&source, span.start));
                format!("; it happens at {file}:{line}")
            });
            let message = format!("{error}{}", away.unwrap_or_default());
            return vec![taught(message, own.unwrap_or(part.span))];
        }
    };
    let mut wrong = whole.broken_rules();
    wrong.sort_by_key(|rule| (&rule.file, &rule.said, rule.start, &rule.path));
    wrong.dedup();
    let wrong = wrong.into_iter();
    wrong
        .map(|rule| {
            let (at, say, of) = (rule.file.as_str(), &rule.said, &rule.path);
            let used = region(file, part, of).filter(|_| at == path);
            let used = used.map(|span| format!(", used at line {}", line_of(source, span.start)));
            told(format!("{say} (`{of}`{})", used.unwrap_or_default()), at, rule.start)
        })
        .collect()
}

fn named<'m>(members: &'m [PartMember], wanted: &str) -> Option<(Span, Option<&'m Expr>)> {
    members.iter().find_map(|member| match member {
        PartMember::Attributed { member, .. } => named(core::slice::from_ref(member.as_ref()), wanted),
        PartMember::Let { name, value, span, .. } | PartMember::Assign { name, value, span, .. } => {
            (name == wanted).then_some((*span, Some(value)))
        }
        PartMember::If { then_members, else_members, .. } => {
            named(then_members, wanted).or_else(|| named(else_members, wanted))
        }
        _ => None,
    })
}

fn made_by(value: &Expr) -> Option<&str> {
    let Expr::Call { callee, args, .. } = value else {
        return None;
    };
    match callee.as_ref() {
        Expr::Ident { name, .. } if name == "cut" => made_by(args.first()?),
        Expr::Ident { name, .. } => Some(name),
        _ => None,
    }
}

fn region(file: &File, main: &PartDecl, path: &str) -> Option<Span> {
    let mut found = None;
    let mut part = Some(main);
    for name in path.split('.').skip(1) {
        let Some((span, value)) = part.and_then(|part| named(&part.members, name)) else {
            break;
        };
        found = Some(span);
        let made = value.and_then(made_by);
        part = made.and_then(|made| parts(file).find(|part| part.name == made));
    }
    found
}

fn word_in(source: &str, within: Span, word: &str) -> Option<Span> {
    let start = usize::try_from(within.start).ok()?;
    let text = source.get(start..usize::try_from(within.end).ok()?)?;
    let part = |one: char| one.is_alphanumeric() || one == '_';
    let (at, _) = text.match_indices(word).find(|(at, _)| {
        let before = text.get(..*at).and_then(|left| left.chars().next_back());
        let after = text.get(at.saturating_add(word.len())..).and_then(|right| right.chars().next());
        !before.is_some_and(part) && !after.is_some_and(part)
    })?;
    let from = u32::try_from(start.saturating_add(at)).ok()?;
    Some(Span::new(from, from.saturating_add(u32::try_from(word.len()).ok()?)))
}

fn quoted(message: &str) -> Vec<&str> {
    let marked = message.split('`').skip(1).step_by(2);
    marked.chain(message.split('"').skip(1).step_by(2)).collect()
}

#[must_use]
pub fn place_of(path: &str, source: &str, message: &str) -> Span {
    let parsed = parse(source);
    main_part(path, &parsed.file).map_or(Span::EMPTY, |main| place_in(&parsed.file, main, source, message))
}

fn place_in(file: &File, main: &PartDecl, source: &str, message: &str) -> Span {
    let fault = message.split(';').next().unwrap_or(message);
    let root = main.name.to_ascii_lowercase();
    let under = |word: &&str| word.strip_prefix(root.as_str()).is_some_and(|rest| rest.starts_with('.'));
    let words = quoted(fault);
    let first = fault.split([':', ' ']).next().unwrap_or(fault);
    let near = [first]
        .into_iter()
        .chain(words.iter().copied())
        .filter(under)
        .find_map(|path| region(file, main, path));
    let loose: Vec<&str> = words
        .into_iter()
        .filter(|word| !word.is_empty() && *word != root && !under(word))
        .collect();
    let search = |within: Span| loose.iter().find_map(|word| word_in(source, within, word));
    near.and_then(search).or_else(|| search(main.span)).or(near).unwrap_or(main.span)
}
