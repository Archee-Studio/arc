use acadrust::entities::Dimension;
use acadrust::objects::{ObjectType, XRecord, XRecordValue};
use acadrust::{CadDocument, EntityType, Handle};

const SHELF: &str = "ARC_ORIGIN";
const NAME: i32 = 1;
const TEXT: i32 = 300;
const SOURCE: &str = "source";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Field,
    Mark,
    Cell { row: usize, column: usize },
    Size,
    Note,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub handle: u64,
    pub kind: Kind,
    pub tag: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Origin {
    pub source: Option<String>,
    pub said: Vec<Said>,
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
            let name = own.block_name.to_ascii_uppercase();
            let titled = super::sign::same_base(&name, crate::paper::TITLE);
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
pub fn said(doc: &CadDocument) -> Vec<Said> {
    let mut out = Vec::new();
    for entity in doc.model_space_entities() {
        read(entity, &mut out);
    }
    let mut paper_blocks: Vec<String> = doc
        .objects
        .values()
        .filter_map(|obj| match obj {
            ObjectType::Layout(layout) if layout.name != "Model" => Some(layout),
            _ => None,
        })
        .filter_map(|layout| {
            doc.block_records
                .iter()
                .find(|br| br.handle == layout.block_record)
                .map(|br| br.name.clone())
        })
        .collect();
    paper_blocks.sort();
    for block_name in paper_blocks {
        for entity in doc.entities_in_block(&block_name) {
            read(entity, &mut out);
        }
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

fn parsed(name: &str, text: &str) -> Option<Said> {
    let mut words = name.splitn(3, ' ');
    let (kind, handle) = (words.next()?, words.next()?);
    let tag = words.next().unwrap_or("");
    let handle = u64::from_str_radix(handle.trim_start_matches("0x"), 16).ok()?;
    let kind = match kind {
        "field" => Kind::Field,
        "mark" => Kind::Mark,
        "cell" => {
            let (row, column) = tag.split_once('.')?;
            Kind::Cell {
                row: row.parse().ok()?,
                column: column.parse().ok()?,
            }
        }
        "size" => Kind::Size,
        "note" => Kind::Note,
        _ => return None,
    };
    let tag = if matches!(kind, Kind::Cell { .. }) {
        ""
    } else {
        tag
    };
    Some(Said {
        handle,
        kind,
        tag: tag.to_owned(),
        text: text.to_owned(),
    })
}

pub(super) fn keep(doc: &mut CadDocument, source: Option<&str>) {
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

#[must_use]
pub fn origin(doc: &CadDocument) -> Option<Origin> {
    let handle = doc.named_objects_dictionary()?.get(SHELF)?;
    let ObjectType::XRecord(record) = doc.objects.get(&handle)? else {
        return None;
    };
    let mut out = Origin::default();
    let mut name: Option<&str> = None;
    for entry in &record.entries {
        let XRecordValue::String(text) = &entry.value else {
            continue;
        };
        match (entry.code, name) {
            (NAME, _) => name = Some(text),
            (TEXT, Some(SOURCE)) => {
                out.source = Some(text.clone());
                name = None;
            }
            (TEXT, Some(own)) => {
                out.said.extend(parsed(own, text));
                name = None;
            }
            _ => {}
        }
    }
    Some(out)
}
