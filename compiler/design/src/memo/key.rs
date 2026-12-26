use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use arc_syntax::{ExprKind, Member};

use super::Key;
use crate::eval::{Engine, ROLE, STUFF};
use crate::library::Of;
use crate::value::{Quantity, Value};

fn hash_usize(hasher: &mut blake3::Hasher, value: usize) {
    hasher.update(&u64::try_from(value).unwrap_or(u64::MAX).to_le_bytes());
}

fn hash_bytes(hasher: &mut blake3::Hasher, tag: u8, bytes: &[u8]) {
    hasher.update(&[tag]);
    hash_usize(hasher, bytes.len());
    hasher.update(bytes);
}

fn hash_quantity(hasher: &mut blake3::Hasher, quantity: &Quantity) {
    hasher.update(b"N");
    let base = if quantity.base.abs() <= 0.0 {
        0.0_f64
    } else {
        quantity.base
    };
    hasher.update(&base.to_bits().to_le_bytes());
    for dim in quantity.dims {
        hasher.update(&dim.to_le_bytes());
    }
    match &quantity.unit {
        Some(unit) => hash_bytes(hasher, b'U', unit.as_bytes()),
        None => {
            hasher.update(b"u");
        }
    }
    match &quantity.fit {
        Some(fit) => hash_bytes(hasher, b'I', fit.as_bytes()),
        None => {
            hasher.update(b"i");
        }
    }
    hasher.update(&[u8::from(quantity.worked)]);
}

fn hash_value(hasher: &mut blake3::Hasher, value: &Value) -> Option<()> {
    match value {
        Value::Number(quantity) => {
            hash_quantity(hasher, quantity);
            Some(())
        }
        Value::Text(text) => {
            hash_bytes(hasher, b'T', text.as_bytes());
            Some(())
        }
        Value::Flag(flag) => {
            hasher.update(&[b'F', u8::from(*flag)]);
            Some(())
        }
        Value::List(items) => {
            hasher.update(b"L");
            hash_usize(hasher, items.len());
            for item in items {
                hash_value(hasher, item)?;
            }
            Some(())
        }
        Value::Record(fields) => {
            hasher.update(b"R");
            hash_usize(hasher, fields.len());
            for (name, item) in fields {
                hash_bytes(hasher, b'K', name.as_bytes());
                hash_value(hasher, item)?;
            }
            Some(())
        }
        Value::Thing { .. } => None,
    }
}

pub(crate) fn solid_key(kind: &'static str, fields: &[(String, Value)]) -> Option<Key> {
    let mut hasher = blake3::Hasher::new();
    hash_bytes(&mut hasher, b'V', arc_syntax::VERSION.as_bytes());
    hash_bytes(&mut hasher, b'S', kind.as_bytes());
    hash_usize(&mut hasher, fields.len());
    for (name, value) in fields {
        hash_bytes(&mut hasher, b'K', name.as_bytes());
        hash_value(&mut hasher, value)?;
    }
    Some(Key(hasher.finalize().into()))
}

fn part_slice(text: &str, start: usize) -> &str {
    let start = start.min(text.len());
    let Some(tail) = text.get(start..) else {
        return "";
    };
    let bytes = tail.as_bytes();
    let mut i = 0_usize;
    let mut depth = 0_usize;
    let mut entered = false;
    let mut in_text = false;
    let mut escaped = false;
    while let Some(&byte) = bytes.get(i) {
        if in_text {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_text = false;
            }
        } else if byte == b'"' {
            in_text = true;
        } else if byte == b'{' {
            depth += 1;
            entered = true;
        } else if byte == b'}' && entered {
            depth -= 1;
            if depth == 0 {
                return tail.get(..=i).unwrap_or(tail);
            }
        }
        i += 1;
    }
    tail
}

fn part_def_hash(
    engine: &Engine<'_>,
    target: (usize, usize),
    cache: &mut BTreeMap<(usize, usize), Key>,
    visiting: &mut BTreeSet<(usize, usize)>,
) -> Key {
    if let Some(&known) = cache.get(&target) {
        return known;
    }
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"P");
    if !visiting.insert(target) {
        hasher.update(b"C");
        hash_usize(&mut hasher, target.0);
        hash_usize(&mut hasher, target.1);
        return Key(hasher.finalize().into());
    }
    if let Some(loaded) = engine.library.files.get(target.0)
        && let Some(part) = loaded.file.parts.get(target.1)
    {
        let text = loaded.source.text.as_str();
        hash_bytes(&mut hasher, b'F', loaded.source.name.as_bytes());
        hasher.update(&[u8::from(loaded.lost)]);
        if !loaded.tables.is_empty() {
            let mut tables: Vec<(&str, &str, &str)> = loaded
                .tables
                .iter()
                .map(|(asked, (path, body))| (asked.as_str(), path.as_str(), body.as_str()))
                .collect();
            tables.sort_unstable();
            hash_usize(&mut hasher, tables.len());
            for (asked, path, body) in tables {
                hash_bytes(&mut hasher, b'T', asked.as_bytes());
                hash_bytes(&mut hasher, b'U', path.as_bytes());
                hash_bytes(&mut hasher, b'B', body.as_bytes());
            }
        }
        hash_bytes(&mut hasher, b'M', part.name.text.as_bytes());
        let slice = part_slice(text, part.name.span.start);
        let end = part.name.span.start.saturating_add(slice.len());
        if engine.ask.swaps.is_empty() {
            let sem = super::disk::semantic_sha256_bytes(slice);
            hash_bytes(&mut hasher, b'A', &sem);
        } else {
            hash_bytes(&mut hasher, b'A', slice.as_bytes());
        }
        if !engine.ask.swaps.is_empty() {
            let mut local: Vec<(usize, u64)> = engine
                .ask
                .swaps
                .iter()
                .filter(|(spot, _)| {
                    spot.file == target.0 && spot.start >= part.name.span.start && spot.start < end
                })
                .map(|(spot, value)| {
                    let base = if value.abs() <= 0.0 { 0.0_f64 } else { *value };
                    (spot.start - part.name.span.start, base.to_bits())
                })
                .collect();
            local.sort_unstable();
            hash_usize(&mut hasher, local.len());
            for (rel_start, bits) in local {
                hash_usize(&mut hasher, rel_start);
                hasher.update(&bits.to_le_bytes());
            }
        }
        for member in &part.members {
            let Member::Set(field) = member else {
                continue;
            };
            let callee = match &field.value.kind {
                ExprKind::Record { of: Some(of), .. } => Some(of.text.as_str()),
                ExprKind::Path(path) => match path.names.as_slice() {
                    [only] => Some(only.text.as_str()),
                    _ => None,
                },
                _ => None,
            };
            let Some(name) = callee else { continue };
            match engine.library.of(target.0, name) {
                Some(Of::Part(cf, cp)) => {
                    let sub = part_def_hash(engine, (cf, cp), cache, visiting);
                    hash_bytes(&mut hasher, b'D', &sub.0);
                    if cf == target.0
                        && let Some(callee_part) = engine.library.part((cf, cp))
                    {
                        let caller_off = part.name.span.start;
                        let callee_off = callee_part.name.span.start;
                        let caller_line = engine.source_line(target.0, caller_off);
                        let callee_line = engine.source_line(cf, callee_off);
                        hasher.update(&[u8::from(caller_off >= callee_off)]);
                        hash_usize(&mut hasher, caller_off.abs_diff(callee_off));
                        hasher.update(&[u8::from(caller_line >= callee_line)]);
                        hash_usize(&mut hasher, caller_line.abs_diff(callee_line));
                    }
                }
                Some(Of::Solid(kind)) => {
                    hash_bytes(&mut hasher, b'S', kind.name.as_bytes());
                }
                None => {}
            }
        }
    }
    visiting.remove(&target);
    let key = Key(hasher.finalize().into());
    cache.insert(target, key);
    key
}

pub(crate) fn part_key(
    engine: &Engine<'_>,
    id: usize,
    def_hashes: &RefCell<BTreeMap<(usize, usize), Key>>,
) -> Option<Key> {
    if engine.ask.study {
        return None;
    }
    let scope = engine.scope(id).ok()?;
    let Of::Part(file, part_idx) = scope.of else {
        return None;
    };
    let mut visiting = BTreeSet::new();
    let def_hash = part_def_hash(
        engine,
        (file, part_idx),
        &mut def_hashes.borrow_mut(),
        &mut visiting,
    );
    let mut hasher = blake3::Hasher::new();
    hash_bytes(&mut hasher, b'V', arc_syntax::VERSION.as_bytes());
    hash_bytes(&mut hasher, b'D', &def_hash.0);
    hasher.update(&[
        u8::from(engine.ask.light),
        u8::from(!engine.ask.swaps.is_empty()),
    ]);
    hash_usize(&mut hasher, engine.ask.hints.len());
    for &hint in engine.ask.hints {
        hash_bytes(&mut hasher, b'H', hint.as_bytes());
    }
    let members = engine.members(&scope);
    for member in members {
        let Member::In(input) = member else {
            continue;
        };
        let value = engine.get(id, &input.name, scope.file).ok()?;
        hash_bytes(&mut hasher, b'I', input.name.text.as_bytes());
        hash_value(&mut hasher, &value)?;
    }
    for extra in [STUFF, ROLE] {
        let owned = members
            .iter()
            .any(|member| matches!(member, Member::In(input) if input.name.text == extra));
        if owned {
            continue;
        }
        if let Some(field) = scope.told(extra) {
            let value = engine.get(id, &field.name, scope.file).ok()?;
            hash_bytes(&mut hasher, b'E', extra.as_bytes());
            hash_value(&mut hasher, &value)?;
        }
    }
    for &hint in engine.ask.hints {
        let owned = members
            .iter()
            .any(|member| matches!(member, Member::In(input) if input.name.text == hint));
        if owned {
            continue;
        }
        if let Some(field) = scope.given(hint) {
            let value = engine.get(id, &field.name, scope.file).ok()?;
            hash_bytes(&mut hasher, b'G', hint.as_bytes());
            hash_value(&mut hasher, &value)?;
        }
    }
    for field in scope.given {
        if field.value.kind == ExprKind::Hole {
            hash_bytes(&mut hasher, b'O', field.name.text.as_bytes());
        }
    }
    Some(Key(hasher.finalize().into()))
}
