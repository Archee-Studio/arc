use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

use acadrust::EntityType;
use acadrust::audit::AuditIssueCode;
use acadrust::objects::ObjectType;
use acadrust::xdata::XDataValue;

use super::count::kinds;
use super::{Entry, Sheet, flat, hex, pair, tidy};
use crate::ink::plain;
use crate::page::spot;

#[derive(Clone, Copy)]
struct AsciiLower<'a>(&'a str);

impl PartialEq for AsciiLower<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.0.eq_ignore_ascii_case(other.0)
    }
}

impl Eq for AsciiLower<'_> {}

impl Hash for AsciiLower<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for byte in self.0.bytes() {
            state.write_u8(byte.to_ascii_lowercase());
        }
        state.write_u8(0xff);
    }
}

fn cmp_ascii_icase(a: &str, b: &str) -> Ordering {
    for (x, y) in a.bytes().zip(b.bytes()) {
        let ord = x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase());
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

fn is_space(name: &str) -> bool {
    let bytes = name.as_bytes();
    (bytes.len() >= 12
        && bytes
            .get(..12)
            .is_some_and(|p| p.eq_ignore_ascii_case(b"*model_space")))
        || (bytes.len() >= 12
            && bytes
                .get(..12)
                .is_some_and(|p| p.eq_ignore_ascii_case(b"*paper_space")))
}

fn format_counts(map: &BTreeMap<&str, usize>) -> Vec<String> {
    let mut rows: Vec<(&str, usize)> = map.iter().map(|(&k, &v)| (k, v)).collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    rows.into_iter().map(|(k, v)| format!("{k} {v}")).collect()
}

pub(super) fn blocks(sheet: &Sheet<'_>) -> Vec<Entry> {
    let mut inserts: HashMap<AsciiLower<'_>, usize> = HashMap::new();
    for entity in sheet.doc.entities() {
        if let EntityType::Insert(own) = entity {
            *inserts.entry(AsciiLower(&own.block_name)).or_default() += 1;
        }
    }
    let mut records: Vec<_> = sheet
        .doc
        .block_records
        .iter()
        .filter(|own| !is_space(&own.name))
        .collect();
    records.sort_by(|a, b| {
        let anon = |name: &str| name.starts_with('*');
        anon(&a.name)
            .cmp(&anon(&b.name))
            .then_with(|| cmp_ascii_icase(&a.name, &b.name))
    });
    let mut out = Vec::with_capacity(records.len());
    for block in records {
        let entities = block
            .entity_handles
            .iter()
            .filter_map(|handle| sheet.doc.get_entity(*handle));
        let (count, found) = kinds(entities);
        let refs = inserts.get(&AsciiLower(&block.name)).copied().unwrap_or(0);
        let said = if found.is_empty() {
            "empty".to_owned()
        } else {
            found.join(", ")
        };
        let handle = hex(block.handle);
        let shown = format!(
            "{}  {count} entities, {refs} inserts, #{handle}: {said}",
            block.name
        );
        out.push(Entry {
            name: block.name.clone(),
            kind: "block",
            count: Some(count),
            number: Some(refs),
            handle: Some(handle),
            kinds: found,
            shown,
            ..Entry::default()
        });
    }
    out
}

pub(super) fn blocks_summary(rows: &[Entry]) -> String {
    let anon = rows.iter().filter(|row| row.name.starts_with('*')).count();
    let user = rows.len().saturating_sub(anon);
    let refs: usize = rows.iter().filter_map(|row| row.number).sum();
    format!(", {user} user, {anon} anonymous, {refs} inserts")
}

pub(super) fn attribs(sheet: &Sheet<'_>) -> Vec<Entry> {
    let mut out = Vec::new();
    for (entity, space) in sheet.shown() {
        let EntityType::Insert(own) = entity else {
            continue;
        };
        let parent = hex(own.common.handle);
        for field in &own.attributes {
            let value = plain(&field.value);
            let at = flat(field.insertion_point);
            let owner = if field.common.owner_handle.is_null() {
                parent.clone()
            } else {
                hex(field.common.owner_handle)
            };
            let handle = hex(field.common.handle);
            let name = format!("attrib{}", out.len() + 1);
            let shown = format!(
                "{name}  {}.{} = \"{value}\" at {}, layer {}, {}, #{handle} (owner #{owner})",
                own.block_name,
                field.tag,
                spot(at),
                field.common.layer,
                space.name
            );
            out.push(Entry {
                name,
                kind: "attrib",
                block: Some(own.block_name.clone()),
                tag: Some(field.tag.clone()),
                text: Some(value),
                at: Some(pair(at)),
                height: Some(tidy(field.height)),
                layer: Some(field.common.layer.clone()),
                layout: Some(space.name.clone()),
                handle: Some(handle),
                owner: Some(owner),
                shown,
                ..Entry::default()
            });
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum AppKey<'a> {
    Name(&'a str),
    Raw(u64),
}

#[derive(Default)]
struct AppStat<'a> {
    records: usize,
    raw_blobs: usize,
    kinds: BTreeMap<&'static str, usize>,
    samples: Vec<&'a str>,
}

fn interesting(app: &str) -> bool {
    let bytes = app.as_bytes();
    (bytes.len() >= 6
        && bytes
            .get(..6)
            .is_some_and(|p| p.eq_ignore_ascii_case(b"GENIUS")))
        || app.eq_ignore_ascii_case("ARC_ORIGIN")
        || app.eq_ignore_ascii_case("ARCHEE")
}

fn capture_samples<'a>(stat: &mut AppStat<'a>, app: &str, values: &'a [XDataValue]) {
    if !interesting(app) || stat.samples.len() >= 3 {
        return;
    }
    for value in values {
        if stat.samples.len() >= 3 {
            break;
        }
        if let XDataValue::String(text) = value {
            let trimmed = text.trim();
            if !trimmed.is_empty() && trimmed.len() <= 48 && !stat.samples.contains(&trimmed) {
                stat.samples.push(trimmed);
            }
        }
    }
}

fn collect_xdata<'d>(
    sheet: &Sheet<'d>,
    app_names: &HashMap<u64, &'d str>,
) -> HashMap<AppKey<'d>, AppStat<'d>> {
    let mut stats: HashMap<AppKey<'d>, AppStat<'d>> = HashMap::new();
    for entity in sheet.doc.entities() {
        let common = entity.common();
        let etype = entity.as_entity().entity_type();
        let etype = if etype.starts_with("DIMENSION_") {
            "DIMENSION"
        } else {
            etype
        };
        for record in common.extended_data.records() {
            let stat = stats
                .entry(AppKey::Name(record.application_name.as_str()))
                .or_default();
            stat.records += 1;
            *stat.kinds.entry(etype).or_default() += 1;
            capture_samples(stat, &record.application_name, &record.values);
        }
        for (app_handle, _) in &common.extended_data.raw_dwg_eed {
            let key = app_names
                .get(app_handle)
                .map_or(AppKey::Raw(*app_handle), |&name| AppKey::Name(name));
            let stat = stats.entry(key).or_default();
            stat.raw_blobs += 1;
            *stat.kinds.entry(etype).or_default() += 1;
        }
    }
    stats
}

fn collect_custom<'d>(sheet: &Sheet<'d>) -> Vec<(&'d str, usize)> {
    let mut custom: BTreeMap<&'d str, usize> = BTreeMap::new();
    for object in sheet.doc.objects.values() {
        if let ObjectType::Unknown { type_name, .. } = object {
            *custom.entry(type_name.as_str()).or_default() += 1;
        }
    }
    let mut rows: Vec<(&'d str, usize)> = custom.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    rows
}

pub(super) fn xdata(sheet: &Sheet<'_>) -> Vec<Entry> {
    let mut app_names: HashMap<u64, &str> = HashMap::new();
    let mut app_handles: HashMap<AsciiLower<'_>, String> = HashMap::new();
    for app in sheet.doc.app_ids.iter() {
        app_names.insert(app.handle.value(), app.name.as_str());
        app_handles.insert(AsciiLower(&app.name), hex(app.handle));
    }
    let mut rows: Vec<(String, AppStat<'_>)> = collect_xdata(sheet, &app_names)
        .into_iter()
        .map(|(key, stat)| {
            let name = match key {
                AppKey::Name(s) => s.to_owned(),
                AppKey::Raw(h) => format!("app#{h:X}"),
            };
            (name, stat)
        })
        .collect();
    rows.sort_by(|a, b| {
        let ta = a.1.records + a.1.raw_blobs;
        let tb = b.1.records + b.1.raw_blobs;
        tb.cmp(&ta).then_with(|| a.0.cmp(&b.0))
    });
    let custom_rows = collect_custom(sheet);
    let mut out = Vec::with_capacity(rows.len() + custom_rows.len());
    for (name, stat) in rows {
        let total = stat.records + stat.raw_blobs;
        let found = format_counts(&stat.kinds);
        let handle = app_handles.get(&AsciiLower(&name)).cloned();
        let htext = handle
            .as_deref()
            .map_or_else(String::new, |h| format!(", #{h}"));
        let sample_text = (!stat.samples.is_empty()).then(|| stat.samples.join(" | "));
        let sample = sample_text
            .as_deref()
            .map_or_else(String::new, |s| format!(" [{s}]"));
        let shown = format!(
            "{name}  {} records, {} raw blobs{htext}: {}{sample}",
            stat.records,
            stat.raw_blobs,
            found.join(", ")
        );
        out.push(Entry {
            name,
            kind: "xdata",
            count: Some(total),
            number: Some(stat.raw_blobs),
            text: sample_text,
            handle,
            kinds: found,
            shown,
            ..Entry::default()
        });
    }
    for (name, count) in custom_rows {
        let shown = format!("{name}  {count} custom objects");
        out.push(Entry {
            name: name.to_owned(),
            kind: "custom",
            count: Some(count),
            shown,
            ..Entry::default()
        });
    }
    out
}

pub(super) fn xdata_summary(rows: &[Entry]) -> String {
    let apps = rows.iter().filter(|row| row.kind == "xdata").count();
    let custom = rows.iter().filter(|row| row.kind == "custom").count();
    let attachments: usize = rows
        .iter()
        .filter(|row| row.kind == "xdata")
        .filter_map(|row| row.count)
        .sum();
    format!(", {apps} apps, {attachments} attachments, {custom} custom types")
}

fn issue_code(code: AuditIssueCode) -> &'static str {
    match code {
        AuditIssueCode::NullHandle => "null_handle",
        AuditIssueCode::DuplicateHandle => "duplicate_handle",
        AuditIssueCode::StorageKeyMismatch => "storage_key_mismatch",
        AuditIssueCode::EntityIndexMismatch => "entity_index_mismatch",
        AuditIssueCode::ObjectMapMismatch => "object_map_mismatch",
        AuditIssueCode::DanglingReference => "dangling_reference",
        AuditIssueCode::OwnerMismatch => "owner_mismatch",
        AuditIssueCode::OwnerCycle => "owner_cycle",
        AuditIssueCode::InvalidGeometry => "invalid_geometry",
        AuditIssueCode::InvalidHandleSeed => "invalid_handle_seed",
        AuditIssueCode::StaleTableKey => "stale_table_key",
        AuditIssueCode::UnsupportedRecord => "unsupported_record",
    }
}

pub(super) fn audit(sheet: &Sheet<'_>) -> Vec<Entry> {
    let report = sheet.doc.audit();
    let mut by_code: BTreeMap<&'static str, usize> = BTreeMap::new();
    for issue in &report.issues {
        *by_code.entry(issue_code(issue.code)).or_default() += 1;
    }
    let summary_kinds = format_counts(&by_code);
    let errors = report.error_count();
    let warnings = report.warning_count();
    let mut out = vec![Entry {
        name: "summary".to_owned(),
        kind: "audit",
        count: Some(report.issues.len()),
        number: Some(errors),
        text: Some(format!(
            "scanned {} entities, {} objects, {} table entries; {errors} errors, {warnings} warnings",
            report.scanned_entities, report.scanned_objects, report.scanned_table_entries
        )),
        kinds: summary_kinds.clone(),
        shown: format!(
            "summary  scanned {} entities, {} objects, {} table entries; {errors} errors, {warnings} warnings{}",
            report.scanned_entities,
            report.scanned_objects,
            report.scanned_table_entries,
            if summary_kinds.is_empty() {
                String::new()
            } else {
                format!(": {}", summary_kinds.join(", "))
            }
        ),
        ..Entry::default()
    }];
    for (index, issue) in report.issues.iter().take(50).enumerate() {
        let code = issue_code(issue.code);
        let handle = issue.handle.map(hex);
        let htext = handle
            .as_deref()
            .map_or_else(String::new, |h| format!(" #{h}"));
        out.push(Entry {
            name: format!("issue{}", index + 1),
            kind: "issue",
            tag: Some(code.to_owned()),
            text: Some(issue.message.clone()),
            handle,
            shown: format!("issue{}  {code}{htext}: {}", index + 1, issue.message),
            ..Entry::default()
        });
    }
    out
}

pub(super) fn audit_summary(rows: &[Entry]) -> String {
    rows.first()
        .and_then(|row| row.number)
        .map_or_else(String::new, |errors| format!(", {errors} errors"))
}
