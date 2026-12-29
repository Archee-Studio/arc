use arc_compiler::provenance::parse_norm_ref;
use arc_compiler::syntax::{Span, TokenKind};

use crate::lsp::desk::Desk;
use crate::lsp::doc::OpenDoc;
use crate::lsp::lens::Lens;
use crate::lsp::symbols::SymbolEntry;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverInfo {
    pub markdown: String,
    pub span: Span,
}

fn told(entry: &SymbolEntry) -> String {
    let lines = |head: &str, all: Vec<String>| {
        let rows: Vec<String> = all.iter().map(|one| format!("\n- {one}")).collect();
        if rows.is_empty() { String::new() } else { format!("\n\n{head}{}", rows.concat()) }
    };
    let coded = |all: &[String]| all.iter().map(|one| format!("`{one}`")).collect();
    let docs = if entry.docs.is_empty() { String::new() } else { format!("\n\n{}", entry.docs.join("\n")) };
    let head = entry.signature.split_once('(').filter(|_| !entry.params.is_empty());
    let (name, inputs) = match head {
        Some((name, _)) => (name, lines("Inputs:", coded(&entry.params))),
        None => (entry.signature.as_str(), String::new()),
    };
    let from = entry.provenance.iter().map(crate::lsp::symbols::ProvenanceInfo::format_line).collect();
    format!(
        "```arcl\n{name}\n```{docs}{inputs}{}{}",
        lines("Ports:", coded(&entry.ports)),
        lines("From:", from)
    )
}

fn citation(raw: &str) -> String {
    match parse_norm_ref(raw) {
        Ok(norm) => format!(
            "**{}**\n\n- body: {}\n- code: {}\n- edition: {}\n- clause: {}",
            norm.canonical_id(),
            norm.body,
            norm.code,
            norm.edition.as_deref().unwrap_or("not stated"),
            norm.clause.as_deref().unwrap_or("not stated")
        ),
        Err(err) => format!("not a citation: {err}"),
    }
}

fn cited(lens: &Lens<'_>, offset: usize) -> Option<HoverInfo> {
    let near = u32::try_from(offset).ok()?;
    let at = lens.words.all.iter().position(|word| word.span.start <= near && near < word.span.end)?;
    let word = lens.words.all.get(at).filter(|word| word.kind == TokenKind::Str)?;
    let before = lens.words.all.get(..at)?.iter().rev();
    let mut before = before.skip_while(|word| matches!(word.kind, TokenKind::Str | TokenKind::Comma | TokenKind::LBracket));
    let per = before.next().is_some_and(|word| word.kind == TokenKind::Per);
    per.then(|| HoverInfo {
        markdown: citation(lens.words.text(word).trim_matches('"')),
        span: word.span,
    })
}

pub(crate) fn hover(desk: &Desk<'_>, doc: &OpenDoc, offset: usize) -> Option<HoverInfo> {
    let lens = Lens::new(desk, &doc.place.path, &doc.text);
    if let Some(info) = cited(&lens, offset) {
        return Some(info);
    }
    let at = lens.words.at(offset)?;
    let target = lens.target(at)?;
    let entry = target.found.entry.as_ref()?;
    let entry = match &target.member {
        Some(member) => entry.children.iter().find(|one| one.name == *member)?,
        None => entry,
    };
    Some(HoverInfo {
        markdown: told(entry),
        span: lens.words.all.get(at)?.span,
    })
}
