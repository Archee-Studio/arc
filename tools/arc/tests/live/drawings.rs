use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};

use acadrust::entities::EntityType;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

static MADE: Mutex<BTreeMap<String, Vec<u8>>> = Mutex::new(BTreeMap::new());

pub(crate) fn drawing(example: &str, ext: &str) -> Vec<u8> {
    let name = format!("live_{example}.{ext}");
    let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(bytes) = made.get(&name) {
        return bytes.clone();
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(&name);
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(&root)
        .args([
            "render",
            &format!("tests/parts/{example}.arcl"),
            "--to",
            ext,
        ])
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(done.status.success(), "{example}: {done:?}");
    let bytes = std::fs::read(&out).unwrap();
    made.insert(name, bytes.clone());
    bytes
}

pub(crate) fn read(bytes: &[u8], ext: &str) -> CadDocument {
    let stream = Cursor::new(bytes.to_vec());
    if ext == "dwg" {
        DwgReader::from_stream(stream).read().unwrap()
    } else {
        DxfReader::from_reader(stream)
            .and_then(DxfReader::read)
            .unwrap()
    }
}

pub(crate) fn written(doc: &CadDocument, ext: &str) -> Vec<u8> {
    if ext == "dwg" {
        DwgWriter::write_to_vec(doc).unwrap()
    } else {
        DxfWriter::new(doc).write_to_vec().unwrap()
    }
}

pub(crate) fn shown(doc: &CadDocument) -> Vec<&EntityType> {
    doc.block_records
        .iter()
        .filter(|own| own.is_model_space() || own.is_paper_space())
        .flat_map(|own| &own.entity_handles)
        .filter_map(|handle| doc.get_entity(*handle))
        .collect()
}

pub(crate) fn hex(entity: &EntityType) -> String {
    format!("{:X}", entity.common().handle.value())
}

type Tags = Vec<(i32, String)>;

struct Told {
    order: BTreeMap<String, Vec<u64>>,
    records: BTreeMap<u64, Tags>,
}

fn number(text: &str) -> Option<u64> {
    u64::from_str_radix(text.trim(), 16).ok()
}

fn told(doc: &CadDocument, top: u64) -> Told {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines();
    let mut records: Vec<Tags> = Vec::new();
    while let (Some(code), Some(value)) = (lines.next(), lines.next()) {
        let code: i32 = code.trim().parse().unwrap();
        if code == 0 {
            records.push(Vec::new());
        }
        if let Some(record) = records.last_mut() {
            record.push((code, value.trim().to_owned()));
        }
    }
    let names: BTreeMap<String, u64> = doc
        .block_records
        .iter()
        .filter(|own| own.name.starts_with('*'))
        .map(|own| (own.name.clone(), own.handle.value()))
        .collect();
    let mut out = Told {
        order: BTreeMap::new(),
        records: BTreeMap::new(),
    };
    let mut home = String::new();
    for mut tags in records {
        let kind = tags[0].1.clone();
        if kind == "SECTION" || kind == "BLOCK" {
            home = tags
                .iter()
                .find(|(code, _)| *code == if kind == "BLOCK" { 330 } else { 2 })
                .map(|(_, value)| value.clone())
                .unwrap_or_default();
        }
        let own = if kind == "DIMSTYLE" { 105 } else { 5 };
        let handle = tags
            .iter()
            .find(|(code, _)| *code == own)
            .and_then(|(_, value)| number(value));
        let Some(handle) = handle.filter(|own| *own < top) else {
            continue;
        };
        for (code, value) in &mut tags {
            let refers = matches!(*code, 5 | 105 | 310..=369 | 390..=399 | 1005);
            if refers && number(value).is_some_and(|own| own >= top) {
                "new".clone_into(value);
            }
            if let Some(own) = names.get(value).filter(|_| matches!(*code, 1..=3)) {
                *value = format!("*{own:X}");
            }
        }
        if kind == "SORTENTSTABLE" {
            let start = tags.iter().position(|(code, _)| *code == 331);
            let (head, pairs) = tags.split_at(start.unwrap_or(tags.len()));
            let mut pairs: Vec<Tags> = pairs.chunks(2).map(<[_]>::to_vec).collect();
            pairs.sort();
            tags = head.iter().cloned().chain(pairs.concat()).collect();
        }
        if kind == "BLOCK_RECORD" {
            let start = tags.iter().position(|(code, _)| *code == 331);
            let users = start.map_or(&mut [][..], |start| &mut tags[start..]);
            let count = users.iter().take_while(|(code, _)| *code == 331).count();
            users[..count].sort();
        }
        if home == "ENTITIES" || home.chars().all(|own| own.is_ascii_hexdigit()) {
            out.order.entry(home.clone()).or_default().push(handle);
        }
        out.records.insert(handle, tags);
    }
    out
}

fn near(a: &str, b: &str) -> bool {
    a == b
        || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(a), Ok(b))
            if (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0))
}

pub(crate) fn same(a: &CadDocument, b: &CadDocument) -> Result<(), String> {
    let seed = |doc: &CadDocument| doc.next_handle().max(doc.header.handle_seed);
    let top = seed(a).min(seed(b));
    if a.header.current_layer_name != b.header.current_layer_name {
        return Err(format!(
            "the current layer is {} and not {}",
            b.header.current_layer_name, a.header.current_layer_name
        ));
    }
    let (a, b) = (told(a, top), told(b, top));
    for handle in a.records.keys().chain(b.records.keys()) {
        let (Some(x), Some(y)) = (a.records.get(handle), b.records.get(handle)) else {
            let side = if a.records.contains_key(handle) {
                "missing"
            } else {
                "extra"
            };
            let held = a.records.get(handle).or_else(|| b.records.get(handle));
            return Err(format!("{handle:X} is {side}: {:?}", held.unwrap()));
        };
        let odd = x.len() != y.len()
            || x.iter()
                .zip(y)
                .any(|(x, y)| x.0 != y.0 || !near(&x.1, &y.1));
        if odd {
            let spot = x
                .iter()
                .zip(y)
                .find(|(x, y)| x.0 != y.0 || !near(&x.1, &y.1));
            return Err(format!(
                "{handle:X} ({}) differs at {spot:?}\n{x:?}\n{y:?}",
                x[0].1
            ));
        }
    }
    if a.order != b.order {
        let spot = a.order.iter().zip(&b.order).find(|(a, b)| a != b);
        return Err(format!("the draw order differs at {spot:X?}"));
    }
    Ok(())
}
