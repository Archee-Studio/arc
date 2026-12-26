use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher};

use crate::folder::record::{Cause, Problem};
use crate::verify::Detail;

const ROOT_CAP: usize = 3;
const CAP_HINT: usize = 2048;
const FLAG_ROOT: u8 = 1;
const FLAG_ECHO: u8 = 2;
const HASH_MUL: u64 = 0x517c_c1b7_2722_0a95;

#[derive(Clone, Copy, Default)]
struct FastBuild;

struct FastHasher(u64);

impl Hasher for FastHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut hash = self.0;
        let (chunks, remainder) = bytes.as_chunks::<8>();
        for &word in chunks {
            hash = (hash.rotate_left(5) ^ u64::from_ne_bytes(word)).wrapping_mul(HASH_MUL);
        }
        for &byte in remainder {
            hash = (hash.rotate_left(5) ^ u64::from(byte)).wrapping_mul(HASH_MUL);
        }
        self.0 = hash;
    }

    fn write_usize(&mut self, value: usize) {
        let wide = u64::try_from(value).unwrap_or(0);
        self.0 = (self.0.rotate_left(5) ^ wide).wrapping_mul(HASH_MUL);
    }

    fn write_u32(&mut self, value: u32) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(value)).wrapping_mul(HASH_MUL);
    }
}

impl BuildHasher for FastBuild {
    type Hasher = FastHasher;

    fn build_hasher(&self) -> FastHasher {
        FastHasher(0)
    }
}

pub(crate) struct Filtered<'a> {
    pub(crate) shown: Vec<&'a Problem>,
    pub(crate) suppressed: usize,
    pub(crate) root_file: String,
    pub(crate) root_line: usize,
}

impl Filtered<'_> {
    pub(crate) fn footer(&self) -> Option<String> {
        if self.suppressed == 0 {
            return None;
        }
        Some(format!(
            "(+{} downstream cascade errors suppressed; fix {}:{} first, or pass --all-errors or --full to see all)",
            self.suppressed, self.root_file, self.root_line
        ))
    }
}

pub(crate) const fn is_zero(value: &usize) -> bool {
    *value == 0
}

const fn is_downstream(cause: Cause) -> bool {
    matches!(
        cause,
        Cause::Check | Cause::Rule | Cause::Miss | Cause::Clash
    )
}

fn starts_ci(tail: &[u8], needle: &[u8]) -> bool {
    tail.get(..needle.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(needle))
}

fn classify_message(message: &str) -> u8 {
    let bytes = message.as_bytes();
    let mut flags = 0_u8;
    for (idx, &byte) in bytes.iter().enumerate() {
        let Some(tail) = bytes.get(idx..) else {
            break;
        };
        match byte {
            b'u' | b'U' => {
                if starts_ci(tail, b"unknown name") {
                    return FLAG_ROOT | FLAG_ECHO;
                }
                if starts_ci(tail, b"unexpected ") || starts_ci(tail, b"undefined") {
                    flags |= FLAG_ROOT;
                }
            }
            b'n' | b'N' => {
                if starts_ci(tail, b"not defined") {
                    return FLAG_ROOT | FLAG_ECHO;
                }
                if starts_ci(tail, b"no such ") {
                    flags |= FLAG_ROOT;
                }
            }
            b'h' | b'H' if starts_ci(tail, b"has no ") => flags |= FLAG_ROOT,
            b'm' | b'M' if starts_ci(tail, b"missing ") => flags |= FLAG_ROOT,
            b'e' | b'E' if starts_ci(tail, b"expected ") => flags |= FLAG_ROOT,
            b'p' | b'P' if starts_ci(tail, b"parse") => flags |= FLAG_ROOT,
            b's' | b'S' if starts_ci(tail, b"syntax") => flags |= FLAG_ROOT,
            b'c' | b'C'
                if starts_ci(tail, b"cannot work out")
                    || starts_ci(tail, b"cannot evaluate")
                    || starts_ci(tail, b"could not evaluate") =>
            {
                flags |= FLAG_ECHO;
            }
            b'd' | b'D' if starts_ci(tail, b"depends on") => flags |= FLAG_ECHO,
            _ => {}
        }
        if flags == (FLAG_ROOT | FLAG_ECHO) {
            return flags;
        }
    }
    flags
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Errors {
    Suppress,
    All,
}

#[derive(Clone, Copy)]
struct FileSlot {
    has_root: bool,
    shown_roots: usize,
}

#[derive(Clone, Copy)]
struct UniqueEntry {
    idx: usize,
    file_id: u32,
    flags: u8,
}

fn slot_mut(slots: &mut [FileSlot], file_id: u32) -> Option<&mut FileSlot> {
    usize::try_from(file_id)
        .ok()
        .and_then(|idx| slots.get_mut(idx))
}

fn keep_selected(reports: Vec<arc_syntax::Report>, keep: Vec<bool>) -> Vec<arc_syntax::Report> {
    reports
        .into_iter()
        .zip(keep)
        .filter_map(|(report, kept)| kept.then_some(report))
        .collect()
}

pub(crate) fn filter_reports(
    reports: Vec<arc_syntax::Report>,
    mode: Errors,
) -> (Vec<arc_syntax::Report>, usize, String, usize) {
    if mode == Errors::All || reports.is_empty() {
        return (reports, 0, String::new(), 0);
    }
    let cap = reports.len().min(CAP_HINT);
    let mut seen: HashSet<(&str, usize, &str), FastBuild> =
        HashSet::with_capacity_and_hasher(cap, FastBuild);
    let mut file_ids: HashMap<&str, u32, FastBuild> = HashMap::with_hasher(FastBuild);
    let mut file_slots: Vec<FileSlot> = Vec::new();
    let mut unique: Vec<UniqueEntry> = Vec::with_capacity(cap);
    let mut any_root = false;

    for (idx, report) in reports.iter().enumerate() {
        if !seen.insert((report.file.as_str(), report.line, report.message.as_str())) {
            continue;
        }
        let file_id = if let Some(&id) = file_ids.get(report.file.as_str()) {
            id
        } else {
            let Ok(id) = u32::try_from(file_slots.len()) else {
                return (reports, 0, String::new(), 0);
            };
            file_ids.insert(report.file.as_str(), id);
            file_slots.push(FileSlot {
                has_root: false,
                shown_roots: 0,
            });
            id
        };
        let flags = classify_message(&report.message);
        if (flags & FLAG_ROOT) != 0
            && let Some(slot) = slot_mut(&mut file_slots, file_id)
        {
            slot.has_root = true;
            any_root = true;
        }
        unique.push(UniqueEntry {
            idx,
            file_id,
            flags,
        });
    }

    let mut keep = vec![false; reports.len()];
    if !any_root {
        for entry in unique {
            if let Some(slot) = keep.get_mut(entry.idx) {
                *slot = true;
            }
        }
        return (keep_selected(reports, keep), 0, String::new(), 0);
    }

    let mut shown_echoes: HashSet<(u32, &str), FastBuild> = HashSet::with_hasher(FastBuild);
    let mut suppressed = 0_usize;
    let mut first_root: Option<usize> = None;

    for entry in unique {
        let Some(report) = reports.get(entry.idx) else {
            continue;
        };
        let Some(slot) = slot_mut(&mut file_slots, entry.file_id) else {
            continue;
        };
        if !slot.has_root {
            if let Some(flag) = keep.get_mut(entry.idx) {
                *flag = true;
            }
            continue;
        }
        let is_root = (entry.flags & FLAG_ROOT) != 0;
        if is_root && first_root.is_none_or(|fi| reports.get(fi).is_some_and(|r| r.file.is_empty()))
        {
            first_root = Some(entry.idx);
        }
        if is_root {
            if slot.shown_roots < ROOT_CAP
                && shown_echoes.insert((entry.file_id, report.message.as_str()))
            {
                slot.shown_roots += 1;
                if let Some(flag) = keep.get_mut(entry.idx) {
                    *flag = true;
                }
            } else {
                suppressed += 1;
            }
        } else if slot.shown_roots > 0 && (entry.flags & FLAG_ECHO) != 0 {
            suppressed += 1;
        } else if let Some(flag) = keep.get_mut(entry.idx) {
            *flag = true;
        }
    }

    let (first_root_file, first_root_line) = if suppressed == 0 {
        (String::new(), 0)
    } else {
        first_root
            .and_then(|fi| reports.get(fi))
            .map_or((String::new(), 0), |r| (r.file.clone(), r.line))
    };

    (
        keep_selected(reports, keep),
        suppressed,
        first_root_file,
        first_root_line,
    )
}

pub(crate) fn shown_reports(reports: Vec<arc_syntax::Report>, mode: Errors) -> String {
    use arc_syntax::Lines as _;
    let (kept, suppressed, root_file, root_line) = filter_reports(reports, mode);
    let mut out: String = kept.iter().map(arc_syntax::Report::show).collect();
    let plural = if kept.len() == 1 { "" } else { "s" };
    out.line(format_args!("{} problem{plural}", kept.len()));
    if let Some(line) = kept
        .first()
        .and_then(|report| crate::ask::next::after_line(&report.text))
    {
        out.line(format_args!("{line}"));
    }
    if suppressed > 0 {
        out.line(format_args!(
            "(+{suppressed} downstream cascade errors suppressed; fix {root_file}:{root_line} first, or pass --all-errors or --full to see all)"
        ));
    }
    out
}

pub(crate) fn filter_with(problems: &[Problem], detail: Detail, mode: Errors) -> Filtered<'_> {
    if detail == Detail::Full || mode == Errors::All || problems.is_empty() {
        return Filtered {
            shown: problems.iter().collect(),
            suppressed: 0,
            root_file: String::new(),
            root_line: 0,
        };
    }
    let cap = problems.len().min(CAP_HINT);
    let mut seen: HashSet<(&str, usize, &str), FastBuild> =
        HashSet::with_capacity_and_hasher(cap, FastBuild);
    let mut unique: Vec<&Problem> = Vec::with_capacity(cap);
    let mut first_root: Option<&Problem> = None;
    let mut has_downstream = false;

    for problem in problems {
        let key = (
            problem.file.as_str(),
            problem.line,
            problem.message.as_str(),
        );
        if seen.insert(key) {
            if first_root.is_none() && problem.cause == Cause::Text {
                first_root = Some(problem);
            }
            if is_downstream(problem.cause) {
                has_downstream = true;
            }
            unique.push(problem);
        }
    }
    let Some(root) = first_root.filter(|_| has_downstream) else {
        return Filtered {
            shown: unique,
            suppressed: 0,
            root_file: String::new(),
            root_line: 0,
        };
    };
    let mut shown: Vec<&Problem> = Vec::with_capacity(ROOT_CAP);
    let mut root_count = 0_usize;
    let mut suppressed = 0_usize;
    for problem in unique {
        if problem.cause == Cause::Text {
            if root_count < ROOT_CAP {
                shown.push(problem);
                root_count += 1;
            } else {
                suppressed += 1;
            }
        } else if is_downstream(problem.cause) {
            suppressed += 1;
        } else {
            shown.push(problem);
        }
    }
    Filtered {
        shown,
        suppressed,
        root_file: root.file.clone(),
        root_line: root.line,
    }
}

#[cfg(test)]
#[path = "cascade.test.rs"]
mod tests;
