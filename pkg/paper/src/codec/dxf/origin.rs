use crate::codec::dxf::doc::{Doc, Entity, EntityKind, Handle, XRecordObj};

const SHELF: &str = "ARC_ORIGIN";
const NAME: i32 = 1;
const TEXT: i32 = 300;
const SOURCE: &str = "source";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Field,
    Mark,
    Cell { row: usize, column: usize },
    Size,
    Note,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Said {
    pub(crate) handle: u64,
    pub(crate) kind: Kind,
    pub(crate) tag: String,
    pub(crate) text: String,
}

fn measured(actual: f64, user_text: &str) -> String {
    let real = format!("{actual:.2}");
    let real = real.trim_end_matches('0').trim_end_matches('.');
    if user_text.is_empty() {
        real.to_owned()
    } else {
        user_text.replace("<>", real)
    }
}

fn read(entity: &Entity, out: &mut Vec<Said>) {
    let handle = entity.common.handle.value();
    let mut put = |kind: Kind, tag: &str, text: String| {
        out.push(Said {
            handle,
            kind,
            tag: tag.to_owned(),
            text,
        });
    };
    match &entity.kind {
        EntityKind::Insert {
            block_name,
            attribs,
            ..
        } => {
            let titled = block_name.eq_ignore_ascii_case(crate::ink::paper::TITLE);
            let kind = if titled { Kind::Field } else { Kind::Mark };
            for field in attribs {
                put(kind, &field.tag, field.value.clone());
            }
        }
        EntityKind::Table(tbl) => {
            for (row, line) in tbl.rows.iter().enumerate() {
                for (column, cell) in line.iter().enumerate() {
                    put(Kind::Cell { row, column }, "", cell.text.clone());
                }
            }
        }
        EntityKind::Dimension { base, .. } => {
            put(Kind::Size, "", measured(base.actual, &base.user_text));
        }
        EntityKind::Text { value, .. } => put(Kind::Note, "", value.clone()),
        _ => {}
    }
}

fn said(doc: &Doc) -> Vec<Said> {
    let mut out = Vec::new();
    let (model, paper) = (doc.handles.model_block, doc.handles.paper_block);
    for entity in doc.entities.iter().filter(|e| e.common.owner == model) {
        read(entity, &mut out);
    }
    for entity in doc.entities.iter().filter(|e| e.common.owner == paper) {
        read(entity, &mut out);
    }
    out
}

fn named(said: &Said) -> String {
    let handle = Handle(said.handle);
    match said.kind {
        Kind::Field => format!("field {handle} {}", said.tag),
        Kind::Mark => format!("mark {handle} {}", said.tag),
        Kind::Cell { row, column } => format!("cell {handle} {row}.{column}"),
        Kind::Size => format!("size {handle}"),
        Kind::Note => format!("note {handle}"),
    }
}

pub(crate) fn keep(doc: &mut Doc, source: Option<&str>) {
    let root = doc.handles.nod;
    let handle = doc.allocate_handle();
    let mut pairs = Vec::new();
    if let Some(source) = source {
        pairs.push((NAME, SOURCE.to_owned()));
        pairs.push((TEXT, source.to_owned()));
    }
    for one in said(doc) {
        pairs.push((NAME, named(&one)));
        pairs.push((TEXT, one.text));
    }
    doc.xrecords.push(XRecordObj {
        handle,
        owner: root,
        pairs,
    });
    if let Some(nod) = doc.dicts.get_mut(&root) {
        nod.add_entry(SHELF.to_owned(), handle);
    }
}
