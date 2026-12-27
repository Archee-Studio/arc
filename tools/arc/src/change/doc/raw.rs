#[cfg(feature = "coordinator")]
pub(super) mod lines;
mod patch;
mod splice;

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use patch::{
    Found, HandleMap, Key, equal, find_nl, hex, keyed, near, next_line, parse_code, push_code3,
    shown, trimmed, upper_ascii_or_string,
};

pub(in crate::change) use splice::{left, splice, taken};

#[derive(Clone, Copy)]
struct Tag<'b> {
    code: i32,
    value: &'b [u8],
}

#[derive(Clone, Copy)]
struct RawTag {
    code: i32,
    start: u32,
    end: u32,
}

#[derive(Clone, Copy)]
struct Record {
    home: u32,
    tag_start: usize,
    tag_end: usize,
    span_start: usize,
    span_end: usize,
    handle: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineEnd {
    Lf,
    CrLf,
}

impl LineEnd {
    const fn bytes(self) -> &'static [u8] {
        match self {
            Self::Lf => b"\n",
            Self::CrLf => b"\r\n",
        }
    }
}

struct Text<'b> {
    bytes: &'b [u8],
    tags: Vec<RawTag>,
    records: Vec<Record>,
    handle_map: HandleMap,
    homes: Vec<String>,
    ends: Vec<Option<usize>>,
    home_lookup: BTreeMap<String, u32>,
    seed: Option<Range<usize>>,
    var_names: Vec<String>,
    var_lookup: BTreeMap<String, u32>,
    vars: BTreeMap<(u32, i32), Range<usize>>,
    end: LineEnd,
}

pub(in crate::change) struct Drift {
    pub(in crate::change) kind: String,
    pub(in crate::change) handle: u64,
    pub(in crate::change) word: String,
    groups: BTreeSet<i32>,
}

impl Drift {
    pub(in crate::change) fn grave(&self) -> bool {
        let mild: &[i32] = match self.kind.as_str() {
            "BLOCK_RECORD" => &[102, 331],
            "BLOCK" => &[70],
            "ACAD_PROXY_ENTITY" => &[95],
            "LAYER" | "STYLE" | "LTYPE" | "DIMSTYLE" | "VIEWPORT" | "LAYOUT" => &[],
            kind if OBJECTS.contains(&kind) => return false,
            _ => &[],
        };
        self.groups.is_empty() || !self.groups.iter().all(|group| mild.contains(group))
    }
}

pub(in crate::change) struct Made<'b> {
    pub(in crate::change) bytes: &'b [u8],
    pub(in crate::change) next: u64,
}

const OBJECTS: [&str; 22] = [
    "DICTIONARY",
    "ACDBDICTIONARYWDFLT",
    "XRECORD",
    "VISUALSTYLE",
    "TABLESTYLE",
    "CELLSTYLEMAP",
    "SORTENTSTABLE",
    "ACDBSECTIONVIEWSTYLE",
    "ACDBDETAILVIEWSTYLE",
    "MATERIAL",
    "PLOTSETTINGS",
    "SCALE",
    "MLEADERSTYLE",
    "MLINESTYLE",
    "ACDBPLACEHOLDER",
    "DICTIONARYVAR",
    "VPORT",
    "VIEW",
    "UCS",
    "APPID",
    "ACAD_PROXY_OBJECT",
    "SUNSTUDY",
];

impl<'b> Text<'b> {
    fn intern_home(&mut self, section: &str, block: &str) -> u32 {
        if block.is_empty()
            && let Some(&id) = self.home_lookup.get(section)
        {
            return id;
        }
        let mut name =
            String::with_capacity(section.len() + usize::from(!block.is_empty()) + block.len());
        name.push_str(section);
        if !block.is_empty() {
            name.push('/');
            name.push_str(block);
        }
        if let Some(&id) = self.home_lookup.get(&name) {
            return id;
        }
        let id = u32::try_from(self.homes.len()).unwrap_or(0);
        self.homes.push(name.clone());
        self.ends.push(None);
        self.home_lookup.insert(name, id);
        id
    }

    fn set_end(&mut self, section: &str, block: &str, start: usize) {
        let id = self.intern_home(section, block);
        if let Some(slot) = self.ends.get_mut(usize::try_from(id).unwrap_or(0)) {
            *slot = Some(start);
        }
    }

    fn intern_var(&mut self, name: &[u8]) -> u32 {
        let s = shown(name);
        if let Some(&id) = self.var_lookup.get(&s) {
            return id;
        }
        let id = u32::try_from(self.var_names.len()).unwrap_or(0);
        self.var_names.push(s.clone());
        self.var_lookup.insert(s, id);
        id
    }

    fn read(bytes: &'b [u8]) -> Found<Self> {
        if bytes.starts_with(b"AutoCAD Binary DXF") {
            return Err("this is a binary DXF; save it as a text DXF or a DWG first".to_owned());
        }
        if u32::try_from(bytes.len()).is_err() {
            return Err("this DXF file is too large to edit in memory".to_owned());
        }
        let first = find_nl(bytes).unwrap_or(0);
        let crlf = bytes.get(..first).is_some_and(|line| line.ends_with(b"\r"));
        let est_tags = bytes.len() / 12 + 32;
        let est_recs = est_tags / 16 + 32;
        let mut out = Self {
            bytes,
            tags: Vec::with_capacity(est_tags),
            records: Vec::with_capacity(est_recs),
            handle_map: HandleMap::with_capacity(est_recs),
            homes: Vec::new(),
            ends: Vec::new(),
            home_lookup: BTreeMap::new(),
            seed: None,
            var_names: Vec::new(),
            var_lookup: BTreeMap::new(),
            vars: BTreeMap::new(),
            end: if crlf { LineEnd::CrLf } else { LineEnd::Lf },
        };
        let mut at = 0_usize;
        let (mut section, mut block) = (String::new(), String::new());
        let mut is_header = false;
        let mut named = false;
        let mut cur_var: Option<u32> = None;
        let mut cur_var_handseed = false;
        let mut cur_home_id = out.intern_home("", "");
        let mut cur_first: &'b [u8] = b"";
        while let Some((code_bytes, start, _)) = next_line(bytes, &mut at) {
            let Some((value, from, end)) = next_line(bytes, &mut at) else {
                break;
            };
            let code = parse_code(code_bytes, start)?;
            let tag_idx = out.tags.len();
            let v_start = u32::try_from(from).unwrap_or(0);
            let v_end = u32::try_from(from + value.len()).unwrap_or(0);
            out.tags.push(RawTag {
                code,
                start: v_start,
                end: v_end,
            });
            if code == 0 {
                if let Some(prev) = out.records.last_mut() {
                    prev.tag_end = tag_idx;
                    if let Some(h) = prev.handle {
                        let rec_idx = out.records.len() - 1;
                        out.handle_map.insert(h, rec_idx);
                    }
                }
                let word = value.trim_ascii();
                match word {
                    b"ENDSEC" => {
                        out.set_end(&section, "", start);
                        section.clear();
                        is_header = false;
                        cur_home_id = out.intern_home("", "");
                    }
                    b"ENDTAB" => {
                        out.set_end(&section, &block, start);
                        block.clear();
                        cur_home_id = out.intern_home(&section, "");
                    }
                    b"ENDBLK" => out.set_end(&section, &block, start),
                    b"BLOCK" => {
                        block.clear();
                        cur_home_id = out.intern_home(&section, "");
                    }
                    _ => {}
                }
                named = matches!(word, b"SECTION" | b"TABLE" | b"BLOCK");
                cur_first = word;
                out.records.push(Record {
                    home: cur_home_id,
                    tag_start: tag_idx,
                    tag_end: tag_idx + 1,
                    span_start: start,
                    span_end: end,
                    handle: None,
                });
                continue;
            }
            let Some(record) = out.records.last_mut() else {
                continue;
            };
            record.span_end = end;
            if code == 2 && named {
                named = false;
                if cur_first == b"SECTION" {
                    section = shown(value);
                    is_header = section == "HEADER";
                    block.clear();
                    cur_home_id = out.intern_home(&section, "");
                } else {
                    block = upper_ascii_or_string(value);
                    let id = out.intern_home(&section, &block);
                    if let Some(rec) = out.records.last_mut() {
                        rec.home = id;
                    }
                    cur_home_id = id;
                }
            }
            let own = if cur_first == b"DIMSTYLE" { 105 } else { 5 };
            if code == own
                && !is_header
                && let Some(rec) = out.records.last_mut()
                && rec.handle.is_none()
            {
                rec.handle = hex(value);
            }
            if is_header {
                if code == 9 {
                    cur_var_handseed = value.trim_ascii() == b"$HANDSEED";
                    cur_var = Some(out.intern_var(value));
                } else if let Some(var_id) = cur_var {
                    if code == 5 && cur_var_handseed {
                        out.seed = Some(from..from + value.len());
                    }
                    out.vars
                        .entry((var_id, code))
                        .or_insert(from..from + value.len());
                }
            } else {
                cur_var = None;
                cur_var_handseed = false;
            }
        }
        if let Some(last) = out.records.last_mut() {
            last.tag_end = out.tags.len();
            if let Some(h) = last.handle {
                let rec_idx = out.records.len() - 1;
                out.handle_map.insert(h, rec_idx);
            }
        }
        if out.records.len() < 2 {
            return Err("this is not a DXF drawing".to_owned());
        }
        Ok(out)
    }

    fn raw_tags(&self, record: &Record) -> &[RawTag] {
        self.tags
            .get(record.tag_start..record.tag_end)
            .unwrap_or_default()
    }

    fn val_of(&self, tag: RawTag) -> &'b [u8] {
        let s = usize::try_from(tag.start).unwrap_or(0);
        let e = usize::try_from(tag.end).unwrap_or(0);
        self.bytes.get(s..e).unwrap_or_default()
    }

    fn tags_of(&self, record: &Record) -> Vec<Tag<'b>> {
        self.raw_tags(record)
            .iter()
            .map(|&tag| Tag {
                code: tag.code,
                value: self.val_of(tag),
            })
            .collect()
    }

    fn record_by_handle(&self, handle: u64) -> Option<(usize, &Record)> {
        let idx = self.handle_map.get(handle)?;
        Some((idx, self.records.get(idx)?))
    }

    fn kind_bytes(&self, record: &Record) -> &'b [u8] {
        self.raw_tags(record)
            .first()
            .map_or(b"", |&tag| self.val_of(tag).trim_ascii())
    }

    fn home_name(&self, record: &Record) -> &str {
        self.homes
            .get(usize::try_from(record.home).unwrap_or(0))
            .map_or("", String::as_str)
    }

    fn end_at(&self, name: &str) -> Option<usize> {
        let id = *self.home_lookup.get(name)?;
        *self.ends.get(usize::try_from(id).unwrap_or(0))?
    }

    fn run(&self, at: usize) -> &[Record] {
        let rest = self.records.get(at + 1..).unwrap_or_default();
        let vertices = rest
            .iter()
            .take_while(|record| self.kind_bytes(record) == b"VERTEX")
            .count();
        let closed = rest
            .get(vertices)
            .is_some_and(|record| self.kind_bytes(record) == b"SEQEND");
        rest.get(..vertices + usize::from(closed))
            .unwrap_or_default()
    }

    fn span_of(&self, at: usize) -> Option<Range<usize>> {
        let first = self.records.get(at)?;
        let last = self.run(at).last().unwrap_or(first);
        Some(first.span_start..last.span_end)
    }

    fn raw_alike(&self, a: &[RawTag], other: &Text<'_>, b: &[RawTag]) -> bool {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(&x, &y)| x.code == y.code && equal(self.val_of(x), other.val_of(y)))
    }

    fn raw_same_shape(&self, a: &[RawTag], other: &Text<'_>, b: &[RawTag]) -> bool {
        let (x, y) = (shape_tags(self, a), shape_tags(other, b));
        x.len() == y.len()
            && x.iter()
                .zip(&y)
                .all(|((c1, v1), (c2, v2))| c1 == c2 && equal(v1, v2))
    }
}

fn shape_tags<'b>(text: &Text<'b>, tags: &[RawTag]) -> Vec<(i32, &'b [u8])> {
    let mut inside = false;
    let mut out = Vec::new();
    for &tag in tags {
        let val = text.val_of(tag);
        if matches!(tag.code, 100 | 1001) {
            inside = tag.code == 100 && !equal(val, b"AcDbEntity");
        }
        if inside {
            out.push((tag.code, val));
        }
    }
    out
}

fn entity_part<'t, 'b>(tags: &'t [Tag<'b>]) -> &'t [Tag<'b>] {
    let start = tags
        .iter()
        .position(|tag| tag.code == 100 && equal(tag.value, b"AcDbEntity"))
        .unwrap_or(tags.len());
    let rest = tags.get(start + 1..).unwrap_or_default();
    let end = rest
        .iter()
        .position(|tag| matches!(tag.code, 100 | 1001))
        .map_or(tags.len(), |at| start + 1 + at);
    tags.get(start..end).unwrap_or_default()
}

fn renamed<'b>(member: &[Tag<'b>], was: &[Tag<'b>], now: &[Tag<'b>]) -> Vec<Tag<'b>> {
    let named = |tags: &[Tag<'b>], code: i32| {
        entity_part(tags)
            .iter()
            .find(|tag| tag.code == code)
            .map(|tag| tag.value)
    };
    member
        .iter()
        .map(|tag| {
            let swap = matches!(tag.code, 6 | 8)
                .then(|| (named(was, tag.code), named(now, tag.code)))
                .and_then(|(was, now)| Some((was?, now?)))
                .filter(|(was, _)| equal(tag.value, was));
            match swap {
                Some((_, now)) => Tag {
                    code: tag.code,
                    value: now,
                },
                None => *tag,
            }
        })
        .collect()
}

fn seeded(text: &Text<'_>) -> bool {
    let seed = text
        .seed
        .as_ref()
        .and_then(|at| text.bytes.get(at.clone()))
        .and_then(hex);
    let top = text.records.iter().filter_map(|record| record.handle).max();
    match (seed, top) {
        (Some(seed), Some(top)) => top < seed,
        _ => true,
    }
}

fn put(tags: &[Tag<'_>], end: LineEnd, out: &mut Vec<u8>) {
    let eol = end.bytes();
    for tag in tags {
        push_code3(tag.code, out);
        out.extend_from_slice(eol);
        out.extend_from_slice(trimmed(tag.value));
        out.extend_from_slice(eol);
    }
}

const fn refers(code: i32) -> bool {
    matches!(code, 5 | 105 | 320..=369 | 390..=399 | 1005)
}

pub(in crate::change) fn drifts(before: &Made<'_>, after: &Made<'_>) -> Found<Vec<Drift>> {
    let (a, b) = rayon::join(|| Text::read(before.bytes), || Text::read(after.bytes));
    let (a, b) = (a?, b?);
    let title = |text: &Text<'_>, record: &Record| {
        text.raw_tags(record)
            .iter()
            .find(|tag| tag.code == 2)
            .map(|&tag| shown(text.val_of(tag)))
    };
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for old in &a.records {
        let Some(handle) = old.handle else {
            continue;
        };
        if a.kind_bytes(old) != b"BLOCK_RECORD" {
            continue;
        }
        let Some(name) = title(&a, old).filter(|name| name.starts_with('*')) else {
            continue;
        };
        if let Some((_, new)) = b.record_by_handle(handle)
            && let Some(new_name) = title(&b, new)
        {
            names.insert(name, new_name);
        }
    }
    let same = |code: i32, x: &[u8], y: &[u8]| {
        let fresh = |value: &[u8], next: u64| hex(value).is_some_and(|own| own >= next);
        equal(x, y)
            || (matches!(code, 10..=59 | 140..=149 | 210..=239 | 1010..=1059) && near(x, y))
            || (refers(code) && fresh(x, before.next) && fresh(y, after.next))
            || (code == 1005
                && hex(y) == Some(0)
                && hex(x).is_some_and(|own| a.handle_map.get(own).is_none()))
            || (matches!(code, 2 | 3) && names.get(&shown(x)) == Some(&shown(y)))
    };
    let drift = |old: &Record, new: Option<&Record>| {
        let handle = old.handle.unwrap_or(0);
        let lost = |word: String, groups: BTreeSet<i32>| Drift {
            kind: shown(a.kind_bytes(old)),
            handle,
            word,
            groups,
        };
        let Some(new) = new else {
            return Some(lost("is gone".to_owned(), BTreeSet::new()));
        };
        let (x, y) = (a.raw_tags(old), b.raw_tags(new));
        if x.len() == y.len()
            && x.iter()
                .zip(y)
                .all(|(&x, &y)| x.code == y.code && same(x.code, a.val_of(x), b.val_of(y)))
        {
            return None;
        }
        let (xt, yt) = (a.tags_of(old), b.tags_of(new));
        let (x, y): (BTreeMap<Key, Tag<'_>>, BTreeMap<Key, Tag<'_>>) = (
            keyed(&xt).into_iter().collect(),
            keyed(&yt).into_iter().collect(),
        );
        let mut groups = BTreeSet::new();
        let mut word = None;
        for key in x.keys().chain(y.keys()) {
            let (was, now) = (x.get(key), y.get(key));
            if matches!((was, now), (Some(was), Some(now)) if same(key.1, was.value, now.value)) {
                continue;
            }
            groups.insert(key.1);
            let say = |tag: Option<&Tag<'_>>| {
                tag.map_or_else(|| "nothing".to_owned(), |tag| shown(tag.value))
            };
            word.get_or_insert_with(|| format!("group {}: {} -> {}", key.1, say(was), say(now)));
        }
        Some(lost(word?, groups))
    };
    let mut out = Vec::new();
    let mut old_handles: Vec<(u64, usize)> = a
        .records
        .iter()
        .enumerate()
        .filter_map(|(idx, rec)| {
            let h = rec.handle?;
            (h < before.next && a.handle_map.get(h) == Some(idx)).then_some((h, idx))
        })
        .collect();
    old_handles.sort_unstable_by_key(|(h, _)| *h);
    for (handle, idx) in old_handles {
        if let Some(old) = a.records.get(idx) {
            out.extend(drift(old, b.record_by_handle(handle).map(|(_, rec)| rec)));
        }
    }
    let old_inner: Vec<usize> = a
        .records
        .iter()
        .enumerate()
        .filter(|(_, own)| {
            own.handle.is_some_and(|own| own >= before.next) && a.kind_bytes(own) == b"VERTEX"
        })
        .map(|(at, _)| at)
        .collect();
    let new_inner: Vec<usize> = b
        .records
        .iter()
        .enumerate()
        .filter(|(_, own)| {
            own.handle.is_some_and(|own| own >= after.next) && b.kind_bytes(own) == b"VERTEX"
        })
        .map(|(at, _)| at)
        .collect();
    for (at, old_idx) in old_inner.iter().enumerate() {
        let new = new_inner.get(at).and_then(|idx| b.records.get(*idx));
        if let Some(old) = a.records.get(*old_idx) {
            out.extend(drift(old, new));
        }
    }
    Ok(out)
}
