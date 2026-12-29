use std::path::PathBuf;

use arc_compiler::syntax::{Span, TokenKind, lex};

use crate::files::{collect_arcl_files, norm_rel_path, read_utf8};
use crate::lsp::desk::Desk;
use crate::lsp::doc::OpenDoc;
use crate::lsp::lens::{Lens, Target};
use crate::lsp::text::{LineIndex, SymbolSpan};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    pub file: PathBuf,
    pub span: SymbolSpan,
    pub declares: bool,
}

fn seen(file: PathBuf, text: &str, span: Span, declares: bool) -> Use {
    Use { file, span: SymbolSpan::from_syntax(span, &LineIndex::build(text)), declares }
}

pub(crate) fn target_at(desk: &Desk<'_>, doc: &OpenDoc, offset: usize) -> Option<Target> {
    let lens = Lens::new(desk, &doc.place.path, &doc.text);
    lens.target(lens.words.at(offset)?)
}

pub(crate) fn definition(desk: &Desk<'_>, doc: &OpenDoc, offset: usize) -> Option<Use> {
    let target = target_at(desk, doc, offset)?;
    let found = &target.found;
    let _ = read_utf8(desk, &found.path).ok()?;
    Some(seen(doc.place.folder.join(&found.path), &found.text, target.declared(), true))
}

pub(crate) fn uses(desk: &Desk<'_>, doc: &OpenDoc, target: &Target) -> Vec<Use> {
    let wanted = target.member.as_deref().unwrap_or(&target.found.name);
    let declared = target.declared();
    let mut files = collect_arcl_files(desk, &[]).unwrap_or_default();
    files.extend(desk.paths());
    let mut files: Vec<&str> = files.iter().map(|one| norm_rel_path(one)).collect();
    files.sort_unstable();
    files.dedup();
    let mut out = Vec::new();
    for path in files {
        let Ok(text) = read_utf8(desk, path) else {
            continue;
        };
        if !text.contains(wanted) {
            continue;
        }
        let lens = Lens::new(desk, path, &text);
        for (at, word) in lens.words.all.iter().enumerate() {
            let named = word.kind == TokenKind::Ident && lens.words.text(word) == wanted;
            if named && lens.target(at).is_some_and(|one| one.same(target)) {
                let declares = path == target.found.path && word.span == declared;
                out.push(seen(doc.place.folder.join(path), &text, word.span, declares));
            }
        }
    }
    out
}

pub(crate) fn is_name(text: &str) -> bool {
    lex(text).first().is_some_and(|word| word.kind == TokenKind::Ident && word.span.slice(text) == text)
}
