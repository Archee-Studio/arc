use acadrust::entities::Dimension;
use acadrust::objects::{ObjectType, XRecord};
use acadrust::{CadDocument, EntityType, Handle};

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

fn measured(dim: &Dimension) -> String {
    let real = format!("{:.2}", dim.measurement());
    let real = real.trim_end_matches('0').trim_end_matches('.');
    match dim.base().text_override() {
        None | Some("") => real.to_owned(),
        Some(text) => text.replace("<>", real),
    }
}

fn read(entity: &EntityType, out: &mut Vec<Said>) {
    let handle = entity.common().handle.value();
    let mut put = |kind: Kind, tag: &str, text: String| {
        out.push(Said {
            handle,
            kind,
            tag: tag.to_owned(),
            text,
        });
    };
    match entity {
        EntityType::Insert(own) => {
            let titled = own
                .block_name
                .eq_ignore_ascii_case(crate::ink::paper::TITLE);
            let kind = if titled { Kind::Field } else { Kind::Mark };
            for field in &own.attributes {
                put(kind, &field.tag, field.value.clone());
            }
        }
        EntityType::Table(own) => {
            for (row, line) in own.rows.iter().enumerate() {
                for (column, cell) in line.cells.iter().enumerate() {
                    let text = cell.text_value().to_owned();
                    put(Kind::Cell { row, column }, "", text);
                }
            }
        }
        EntityType::Dimension(own) => put(Kind::Size, "", measured(own)),
        EntityType::Text(own) => put(Kind::Note, "", own.value.clone()),
        EntityType::MText(own) => put(Kind::Note, "", own.value.clone()),
        _ => {}
    }
}

#[must_use]
pub(crate) fn said(doc: &CadDocument) -> Vec<Said> {
    let mut out = Vec::new();
    let paper = doc.entities_in_block("*Paper_Space");
    for entity in doc.model_space_entities().chain(paper) {
        read(entity, &mut out);
    }
    out
}

fn named(said: &Said) -> String {
    let handle = Handle::new(said.handle);
    match said.kind {
        Kind::Field => format!("field {handle} {}", said.tag),
        Kind::Mark => format!("mark {handle} {}", said.tag),
        Kind::Cell { row, column } => format!("cell {handle} {row}.{column}"),
        Kind::Size => format!("size {handle}"),
        Kind::Note => format!("note {handle}"),
    }
}

pub(crate) fn keep(doc: &mut CadDocument, source: Option<&str>) {
    let root = doc.header.named_objects_dict_handle;
    let mut record = XRecord::named(SHELF);
    record.handle = doc.allocate_handle();
    record.owner = root;
    if let Some(source) = source {
        record.add_string(NAME, SOURCE);
        record.add_string(TEXT, source);
    }
    for one in said(doc) {
        record.add_string(NAME, named(&one));
        record.add_string(TEXT, one.text);
    }
    let handle = record.handle;
    if let Some(names) = doc.named_objects_dictionary_mut() {
        names.add_entry(SHELF, handle);
        doc.objects.insert(handle, ObjectType::XRecord(record));
    }
}
