use arc_design::{Holds, Value, WORDS, about, form};
use arc_syntax::{Field, Lines as _, Member, Span, TokenKind, describe, kind, lex};

use crate::names::{Mark, Symbol, What};
use crate::store::Store;
use crate::text::slice;
use crate::view::View;

const WIDE: usize = 160;
const MANY: usize = 4;

pub(crate) fn short(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= WIDE {
        return line;
    }
    let kept: String = line.chars().take(WIDE).collect();
    format!("{kept} ...")
}

fn code(text: &str) -> String {
    format!("```arcl\n{text}\n```\n")
}

fn part(store: &Store, file: &str, name: &str) -> Option<String> {
    let parsed = store.parsed(file)?;
    let mut parts = parsed.file.parts.iter();
    let part = parts.find(|part| part.name.text == name)?;
    let mut out = code(&form(&parsed.source, part));
    let note = about(part);
    if !note.is_empty() {
        out.line(format_args!("{note}\n"));
    }
    out.add(format_args!("{file}"));
    Some(out)
}

pub(crate) fn written(store: &Store, file: &str, part: &str, name: &str) -> Option<String> {
    let parsed = store.parsed(file)?;
    let mut parts = parsed.file.parts.iter();
    let part = parts.find(|own| own.name.text == part)?;
    let text = |from: Span, to: Span| short(slice(&parsed.source.text, from.to(to)));
    let end = |field: &Field| {
        let origin = field.origin.as_ref();
        origin.map_or(field.value.span, |origin| origin.span)
    };
    Some(match part.member(name)? {
        Member::In(input) => {
            let end = input.origin.as_ref().map(|origin| origin.span);
            let end = end.or(input.value.as_ref().map(|value| value.span));
            let end = end.or(input.kind.as_ref().map(|kind| kind.span));
            format!(
                "in {}",
                text(input.name.span, end.unwrap_or(input.name.span))
            )
        }
        Member::Let(field) => format!("let {}", text(field.name.span, end(field))),
        Member::Seal(field) => format!("seal {}", text(field.name.span, end(field))),
        Member::Set(field) => text(field.name.span, end(field)),
        Member::Join(_) | Member::Check { .. } | Member::When { .. } => return None,
    })
}

fn values(view: &View, mark: &Mark, out: &mut String) {
    let Some(at) = mark.part else { return };
    let found = view.values(at, &mark.trail);
    let plain: Vec<(&str, String)> = found
        .iter()
        .filter(|(_, value)| !matches!(value, Value::Thing { .. }))
        .map(|(path, value)| (*path, short(&value.to_string())))
        .collect();
    let Some((_, first)) = plain.first() else {
        return;
    };
    if plain.iter().all(|(_, value)| value == first) {
        out.line(format_args!("= `{first}`\n"));
        return;
    }
    for (path, value) in plain.iter().take(MANY) {
        out.line(format_args!("- {path}: `{value}`"));
    }
    if plain.len() > MANY {
        out.line(format_args!("- and {} more", plain.len() - MANY));
    }
}

fn known(store: &Store, view: &View, mark: &Mark, symbol: &Symbol) -> Option<String> {
    match symbol {
        Symbol::File(file) => {
            let parsed = store.parsed(file)?;
            let names = parsed.file.parts.iter().map(|part| part.name.text.as_str());
            Some(format!("{file}: {}", names.collect::<Vec<_>>().join(", ")))
        }
        Symbol::Part { file, part: name } => part(store, file, name),
        Symbol::Member { file, part, name } => {
            let mut out = code(&written(store, file, part, name)?);
            values(view, mark, &mut out);
            Some(out)
        }
        Symbol::Rule(index) => view.parsed.file.rules.get(*index)?.say.clone(),
        Symbol::Bind { rule, binding } => {
            let rule = view.parsed.file.rules.get(*rule)?;
            let (name, of) = rule.binds.get(*binding)?;
            Some(code(&format!("for {} in {}", name.text, of.text)))
        }
    }
}

fn holds(holds: Holds) -> String {
    match holds {
        Holds::Plain(kind) => kind.to_owned(),
        Holds::One(words) => words
            .iter()
            .map(|word| format!("\"{word}\""))
            .collect::<Vec<_>>()
            .join(" "),
        Holds::Place => "the name of a place, in quotes".to_owned(),
        Holds::Record(words) => {
            let names = words.iter().map(|word| word.name);
            format!("{{ {} }}", names.collect::<Vec<_>>().join(", "))
        }
    }
}

fn marked(store: &Store, view: &View, mark: &Mark) -> Option<String> {
    Some(match &mark.what {
        What::Known(symbol) => return known(store, view, mark, symbol),
        What::Solid(kind) => {
            let slots = kind.slots.iter().map(|slot| {
                let may = if slot.need { "" } else { "?" };
                format!("{}{may}: {}", slot.name, slot.kind)
            });
            let slots = slots.collect::<Vec<_>>().join(", ");
            let mut out = code(&format!("{} {{ {slots} }}", kind.name));
            out.add(format_args!("{}", kind.about()));
            out
        }
        What::Slot(slot, _) => {
            let mut out = code(&format!("{}: {}", slot.name, slot.kind));
            values(view, mark, &mut out);
            out.add(format_args!("{}", slot.note));
            out
        }
        What::Face => "a face to join things to".to_owned(),
        What::Function(function) => format!("{}{}", code(function.form), function.note),
        What::Word(word) => format!(
            "{}{}",
            code(&format!("{}: {}", word.name, holds(word.holds))),
            word.note
        ),
        What::Data(_) => {
            let mut out = String::new();
            values(view, mark, &mut out);
            return (!out.is_empty()).then_some(out);
        }
    })
}

pub(crate) fn hover(store: &Store, view: &View, offset: usize) -> Option<(Span, String)> {
    if let Some(mark) = view.mark(offset) {
        return marked(store, view, mark).map(|text| (mark.span, text));
    }
    let (tokens, _) = lex(&view.parsed.source);
    let token = tokens
        .iter()
        .find(|token| (token.span.start..token.span.end).contains(&offset))?;
    let text = match &token.kind {
        TokenKind::Number { unit, .. } => {
            let kind = unit
                .as_ref()
                .map_or_else(|| "number".to_owned(), |unit| describe(unit.dims));
            format!(
                "{}{kind}",
                code(slice(&view.parsed.source.text, token.span))
            )
        }
        TokenKind::Word(word) => {
            let mut known = WORDS.iter();
            match known.find(|(form, _)| form.split(' ').next() == Some(word)) {
                Some((form, note)) => format!("{}{note}", code(form)),
                None => format!("a kind of value: {}", kind(word).map(describe)?),
            }
        }
        _ => return None,
    };
    Some((token.span, text))
}
