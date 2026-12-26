use std::collections::{BTreeMap, HashMap};

use acadrust::EntityType;
use acadrust::types::Handle;
use unicode_normalization::UnicodeNormalization as _;
use unicode_normalization::char::is_combining_mark;

use super::super::paper::centres;
use super::{Reader, Tag, tagged};

const BOM_ROW: &str = "bom.row.";
const BOM_TABLE: &str = "table.bom";
const NAME_HEADERS: [&str; 2] = ["tengoi", "name"];
const NAME_ROLE: &str = "cell.name";
const TEXT_LABEL_CHARS: usize = 48;
const PLAIN_ROLES: [(&str, &str); 5] = [
    ("line", "Line"),
    ("text", "Text"),
    ("dimension", "Dimension"),
    ("hatch", "Hatch"),
    ("block", "Block"),
];

struct Cell {
    text: String,
    role: String,
    handle: Handle,
}

fn folded(text: &str) -> String {
    text.nfkc()
        .collect::<String>()
        .to_lowercase()
        .replace('đ', "d")
        .nfd()
        .filter(|c| !is_combining_mark(*c) && !c.is_whitespace())
        .collect()
}

fn numeric(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_digit() || c.is_whitespace() || matches!(c, '.' | ','))
}

fn row_item(tag: &Tag) -> Option<u32> {
    tag.item.or_else(|| {
        tag.id
            .strip_prefix(BOM_ROW)
            .filter(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|rest| rest.parse().ok())
    })
}

fn clipped(text: &str) -> String {
    text.chars().take(TEXT_LABEL_CHARS).collect()
}

impl Reader<'_> {
    fn cell_text(&self, entity: &EntityType) -> Option<String> {
        match entity {
            EntityType::MText(mtext) => Some(self.mtext(mtext).text),
            EntityType::Text(text) => Some(self.line_text(text).text),
            _ => None,
        }
    }

    fn plain_label(&self, xid: &str, role: &str) -> Option<String> {
        let (_, plain) = PLAIN_ROLES.iter().find(|(own, _)| *own == role)?;
        if role != "text" && role != "block" {
            return Some((*plain).to_owned());
        }
        let entity = xid
            .strip_prefix(role)
            .and_then(|rest| rest.strip_prefix('.'))
            .and_then(|hex| u64::from_str_radix(hex, 16).ok())
            .and_then(|handle| self.doc.get_entity(Handle::new(handle)));
        let text = match (role, entity) {
            ("block", Some(EntityType::Insert(insert))) if !insert.block_name.starts_with('*') => {
                Some(insert.block_name.clone())
            }
            ("block", _) => None,
            (_, Some(entity)) => self.cell_text(entity),
            (_, None) => None,
        };
        Some(
            text.filter(|text| !text.is_empty())
                .map_or_else(|| (*plain).to_owned(), |text| clipped(&text)),
        )
    }

    fn bom_names(&self, rows: &BTreeMap<u32, Vec<Cell>>, header: &[Cell]) -> HashMap<u32, String> {
        let name_header = header
            .iter()
            .find(|cell| NAME_HEADERS.contains(&folded(&cell.text).as_str()));
        let unnamed: Vec<Handle> = rows
            .values()
            .filter(|cells| !cells.iter().any(|cell| cell.role == NAME_ROLE))
            .flatten()
            .map(|cell| cell.handle)
            .chain(name_header.map(|cell| cell.handle))
            .collect();
        let centre: HashMap<Handle, f64> = match name_header {
            Some(_) => centres(self.doc, &unnamed)
                .unwrap_or_default()
                .into_iter()
                .zip(&unnamed)
                .filter_map(|(centre, handle)| centre.map(|x| (*handle, x)))
                .collect(),
            None => HashMap::new(),
        };
        let column = name_header.and_then(|cell| centre.get(&cell.handle).copied());
        let mut names = HashMap::new();
        for (item, cells) in rows {
            let texts: Vec<&Cell> = cells.iter().filter(|cell| !cell.text.is_empty()).collect();
            let mut chosen = texts.iter().find(|cell| cell.role == NAME_ROLE).copied();
            if chosen.is_none()
                && let Some(column) = column
            {
                chosen = texts
                    .iter()
                    .filter_map(|cell| {
                        centre
                            .get(&cell.handle)
                            .map(|x| ((x - column).abs(), *cell))
                    })
                    .reduce(|best, one| if one.0 < best.0 { one } else { best })
                    .map(|(_, cell)| cell);
            }
            if chosen.is_none() {
                chosen = texts
                    .iter()
                    .filter(|cell| !numeric(&cell.text))
                    .copied()
                    .reduce(|best, one| {
                        if one.text.chars().count() > best.text.chars().count() {
                            one
                        } else {
                            best
                        }
                    });
            }
            if let Some(cell) = chosen {
                names.insert(*item, cell.text.clone());
            }
        }
        names
    }

    pub(super) fn labels(&self, handles: &[Handle]) -> Vec<(String, Option<String>)> {
        let mut first: Vec<Tag> = Vec::new();
        let mut known: HashMap<String, usize> = HashMap::new();
        let mut items: HashMap<String, u32> = HashMap::new();
        let mut rows: BTreeMap<u32, Vec<Cell>> = BTreeMap::new();
        let mut header: Vec<Cell> = Vec::new();
        for handle in handles {
            let Some(entity) = self.doc.get_entity(*handle) else {
                continue;
            };
            let Some(tag) = tagged(entity) else {
                continue;
            };
            if let Some(item) = tag.item {
                items.entry(tag.id.clone()).or_insert(item);
            }
            let bom = tag.id.starts_with(BOM_ROW) || tag.id == BOM_TABLE;
            if let Some(text) = bom.then(|| self.cell_text(entity)).flatten() {
                let cell = Cell {
                    text,
                    role: tag.role.clone(),
                    handle: *handle,
                };
                if tag.id == BOM_TABLE {
                    header.push(cell);
                } else if let Some(row) = row_item(&tag) {
                    rows.entry(row).or_default().push(cell);
                }
            }
            if !known.contains_key(&tag.id) {
                known.insert(tag.id.clone(), first.len());
                first.push(tag);
            }
        }
        let names = self.bom_names(&rows, &header);
        first
            .into_iter()
            .map(|tag| {
                let label = match items.get(&tag.id) {
                    Some(item) => names.get(item).cloned(),
                    None => self.plain_label(&tag.id, &tag.role),
                };
                (tag.id, label)
            })
            .collect()
    }
}
