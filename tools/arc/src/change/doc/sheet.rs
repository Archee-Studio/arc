use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, EntityType, Handle};

use super::raw::{self, Made};

type Found<T> = Result<T, String>;

const LAST: u64 = u64::MAX >> 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::change) enum Form {
    Dxf,
    Dwg,
}

impl Form {
    pub(in crate::change) fn of(path: &str) -> Option<Self> {
        let end = Path::new(path).extension()?.to_str()?.to_lowercase();
        match end.as_str() {
            "dxf" => Some(Self::Dxf),
            "dwg" => Some(Self::Dwg),
            _ => None,
        }
    }
}

#[cfg_attr(feature = "coordinator", derive(Clone))]
pub(in crate::change) struct Sheet {
    pub(in crate::change) doc: CadDocument,
    was: CadDocument,
    first: Arc<OnceLock<Vec<u8>>>,
    #[cfg(feature = "coordinator")]
    lines: Arc<OnceLock<Option<raw::lines::Lines>>>,
    bytes: Vec<u8>,
    form: Form,
    pub(in crate::change) unread: usize,
}

pub(in crate::change) struct Saved {
    pub(in crate::change) bytes: Vec<u8>,
    pub(in crate::change) kept: usize,
    pub(in crate::change) drifts: Vec<raw::Drift>,
    pub(in crate::change) current_layer: String,
    #[cfg(feature = "coordinator")]
    pub(in crate::change) next: u64,
}

fn doc_top(doc: &CadDocument) -> u64 {
    use acadrust::tables::TableEntry as _;
    let mut top = doc.header.handle_seed.saturating_sub(1);
    let mut bump = |handle: Handle| top = top.max(handle.value());
    macro_rules! scan {
        ($table:expr) => {{
            bump($table.handle());
            for entry in $table.iter() {
                bump(entry.handle());
            }
        }};
    }
    scan!(doc.layers);
    scan!(doc.line_types);
    scan!(doc.text_styles);
    scan!(doc.dim_styles);
    scan!(doc.app_ids);
    scan!(doc.views);
    scan!(doc.vports);
    scan!(doc.ucss);
    scan!(doc.vx_table);
    scan!(doc.block_records);
    for record in doc.block_records.iter() {
        bump(record.block_entity_handle);
        bump(record.block_end_handle);
        for handle in &record.entity_handles {
            bump(*handle);
        }
    }
    for entity in doc.entities() {
        bump(entity.common().handle);
    }
    for handle in doc.objects.keys() {
        bump(*handle);
    }
    top
}

fn written(doc: &CadDocument) -> Found<Vec<u8>> {
    DxfWriter::new(doc)
        .write_to_vec()
        .map_err(|err| format!("the drawing cannot be written: {err}"))
}

fn decoded(bytes: &[u8], form: Form) -> Found<(CadDocument, usize)> {
    let stream = Cursor::new(bytes.to_vec());
    let read = match form {
        Form::Dwg => DwgReader::from_stream(stream).read_with_stats(),
        Form::Dxf => DxfReader::from_reader(stream).and_then(DxfReader::read_with_stats),
    };
    let read = read.map_err(|err| format!("the drawing cannot be read: {err}"))?;
    let unread = read.stats.skipped_source_records + read.stats.recovered_errors;
    let mut doc = read.document;
    arc_drawing::pictured(&mut doc);
    Ok((doc, unread))
}

fn placings(was: &CadDocument, doc: &CadDocument) -> Vec<(String, Vec<Handle>)> {
    let gone = |own: &Handle| was.get_entity(*own).is_some() && doc.get_entity(*own).is_none();
    let mut tables: BTreeMap<&str, Vec<Handle>> = BTreeMap::new();
    for own in doc.entities() {
        if let EntityType::Table(own) = own {
            let held = tables.entry(own.block_name.as_str()).or_default();
            held.push(own.common.handle);
        }
    }
    let records = doc.block_records.iter().filter_map(|record| {
        let mut held = record.insert_handles.clone();
        held.retain(|own| !gone(own));
        for own in tables.get(record.name.as_str()).into_iter().flatten() {
            if was.get_entity(*own).is_none() && !held.contains(own) {
                held.push(*own);
            }
        }
        (held != record.insert_handles).then(|| (record.name.clone(), held))
    });
    records.collect()
}

fn pruned<'d>(was: &CadDocument, doc: &'d CadDocument) -> Cow<'d, CadDocument> {
    let removed: BTreeSet<Handle> = doc
        .block_records
        .iter()
        .flat_map(|record| record.entity_handles.iter().copied())
        .filter(|handle| doc.get_entity(*handle).is_none())
        .collect();
    let loose: Vec<Handle> = doc
        .entities()
        .map(EntityType::common)
        .filter(|own| own.reactors.iter().any(|held| removed.contains(held)))
        .map(|own| own.handle)
        .collect();
    let placings = placings(was, doc);
    if loose.is_empty() && placings.is_empty() {
        return Cow::Borrowed(doc);
    }
    let mut out = doc.clone();
    for (name, held) in placings {
        if let Some(record) = out.block_records.get_mut(&name) {
            record.insert_handles = held;
        }
    }
    for handle in loose {
        if let Some(own) = out.get_entity_mut(handle) {
            let reactors = &mut own.common_mut().reactors;
            reactors.retain(|held| !removed.contains(held));
        }
    }
    Cow::Owned(out)
}

fn graphic(doc: &CadDocument) -> BTreeMap<u64, &EntityType> {
    doc.entities()
        .map(|entity| (entity.common().handle.value(), entity))
        .collect()
}

fn gone<'n>(names: impl Iterator<Item = &'n str>, held: &dyn Fn(&str) -> bool) -> Vec<String> {
    let old = names.filter(|name| !held(name));
    old.map(str::to_owned).collect()
}

impl Sheet {
    pub(in crate::change) fn open(path: &str) -> Found<Self> {
        let form = Form::of(path).ok_or_else(|| format!("{path} is no .dxf or .dwg drawing"))?;
        let bytes = std::fs::read(path).map_err(|err| format!("{path} cannot be read: {err}"))?;
        Self::read(bytes, form).map_err(|err| format!("{path}: {err}"))
    }

    pub(in crate::change) fn read(bytes: Vec<u8>, form: Form) -> Found<Self> {
        let (mut doc, unread) = decoded(&bytes, form)?;
        let mut top = doc_top(&doc);
        if form == Form::Dxf {
            top = top.max(raw::taken(&bytes)?.into_iter().max().unwrap_or(0));
        }
        if top > LAST {
            return Err(format!(
                "the drawing holds the handle {top:X}, which leaves no room for new ones; save it again in a CAD program"
            ));
        }
        if doc.next_handle() <= top {
            doc.header.handle_seed = top;
            doc.allocate_handle();
        }
        Ok(Self {
            was: doc.clone(),
            first: Arc::default(),
            #[cfg(feature = "coordinator")]
            lines: Arc::default(),
            doc,
            bytes,
            form,
            unread,
        })
    }

    #[cfg(feature = "coordinator")]
    pub(super) fn single_line(&self, previous: Handle, handle: Handle) -> Option<Self> {
        let lines = self
            .lines
            .get_or_init(|| raw::lines::Lines::index(&self.bytes))
            .as_ref()?;
        let bytes = lines.single(&self.bytes, previous.value(), handle.value())?;
        Self::read(bytes, Form::Dxf).ok()
    }

    pub(in crate::change) const fn form(&self) -> Form {
        self.form
    }

    pub(in crate::change) const fn unread(&self) -> usize {
        self.unread
    }

    pub(in crate::change) fn touched(&self) -> BTreeSet<u64> {
        let (old, new) = (graphic(&self.was), graphic(&self.doc));
        let changed = new
            .iter()
            .filter(|(handle, entity)| old.get(handle) != Some(entity));
        let gone = old.keys().filter(|handle| !new.contains_key(handle));
        changed
            .map(|(handle, _)| *handle)
            .chain(gone.copied())
            .collect()
    }

    pub(in crate::change) fn save(&self, to: Form) -> Found<Saved> {
        let touched = self.touched();
        let kept = graphic(&self.was)
            .keys()
            .filter(|handle| !touched.contains(handle))
            .count();
        let doc = pruned(&self.was, &self.doc);
        let spliced = self.form == Form::Dxf && to == Form::Dxf;
        let (now, before) = rayon::join(|| written(&doc), || spliced.then(|| self.first()));
        let now = now?;
        let now = Made {
            bytes: &now,
            next: doc.next_handle(),
        };
        let bytes = if let Some(before) = before {
            self.splice(before?, &now)?
        } else if to == Form::Dwg {
            DwgWriter::write_to_vec(&doc)
                .map_err(|err| format!("the drawing cannot be written: {err}"))?
        } else {
            now.bytes.to_vec()
        };
        let (again, _) = decoded(&bytes, to)?;
        let read = written(&again)?;
        let read = Made {
            bytes: &read,
            next: again.next_handle(),
        };
        Ok(Saved {
            drifts: raw::drifts(&now, &read)?,
            bytes,
            kept,
            #[cfg(feature = "coordinator")]
            next: again.next_handle().max(again.header.handle_seed),
            current_layer: again.header.current_layer_name,
        })
    }

    fn first(&self) -> Found<&[u8]> {
        if let Some(held) = self.first.get() {
            return Ok(held);
        }
        let made = written(&self.was)?;
        Ok(self.first.get_or_init(|| made))
    }

    fn splice(&self, before: &[u8], now: &Made<'_>) -> Found<Vec<u8>> {
        let before = Made {
            bytes: before,
            next: self.was.next_handle(),
        };
        let bytes = raw::splice(&self.bytes, &before, now, &self.ahead())?;
        let layers = gone(self.was.layers.names(), &|name| {
            self.doc.layers.contains(name)
        });
        let styles = gone(self.was.text_styles.names(), &|name| {
            self.doc.text_styles.contains(name)
        });
        let blocks = gone(self.was.block_records.names(), &|name| {
            self.doc.block_records.contains(name)
        });
        for (codes, names) in [(&[8, 1003][..], layers), (&[7], styles), (&[2], blocks)] {
            for (code, name) in codes
                .iter()
                .flat_map(|code| names.iter().map(move |name| (*code, name)))
            {
                if let Some(held) = raw::left(&bytes, code, name)? {
                    return Err(format!(
                        "{held} still uses the old name `{name}` in a way this cannot change; rename it in a CAD program"
                    ));
                }
            }
        }
        Ok(bytes)
    }

    fn ahead(&self) -> BTreeMap<u64, u64> {
        let mut out = BTreeMap::new();
        for record in self.doc.block_records.iter() {
            let mut next = None;
            for handle in record.entity_handles.iter().rev() {
                if self.doc.get_entity(*handle).is_none() {
                    continue;
                }
                if self.was.get_entity(*handle).is_some() {
                    next = Some(handle.value());
                } else if let Some(next) = next {
                    out.insert(handle.value(), next);
                }
            }
        }
        out
    }

    #[cfg(feature = "coordinator")]
    pub(in crate::change) fn strays(&self, other: &CadDocument) -> Found<bool> {
        let (own, held) = (written(&self.doc)?, written(other)?);
        let own = Made {
            bytes: &own,
            next: self.doc.next_handle(),
        };
        let held = Made {
            bytes: &held,
            next: other.next_handle(),
        };
        let drifts = raw::drifts(&own, &held)?;
        Ok(drifts.iter().any(raw::Drift::grave))
    }

    pub(in crate::change) const fn before(&self) -> &CadDocument {
        &self.was
    }
}

pub(in crate::change) fn home(doc: &CadDocument, owner: Handle) -> (&'static str, String) {
    let record = doc.block_records.iter().find(|one| one.handle == owner);
    let Some(record) = record else {
        return ("model", String::new());
    };
    let name = record.name.clone();
    if name.eq_ignore_ascii_case("*Model_Space") {
        ("model", String::new())
    } else if name.to_lowercase().starts_with("*paper_space") {
        ("paper", name)
    } else {
        ("block", name)
    }
}

#[cfg(test)]
#[path = "sheet.test.rs"]
mod tests;
