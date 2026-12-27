use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use super::Made;
use super::Record;
use super::Tag;
use super::Text;
use super::patch::{
    Found, broken, equal, format_hex_upper, hex, next_line, parse_code, patched, shown,
};
use super::put;
use super::refers;
use super::renamed;
use super::seeded;

const BIN_ERR: &str = "this is a binary DXF; save it as a text DXF or a DWG first";

struct Sides<'t, 'b> {
    own: &'t Text<'b>,
    was: &'t Text<'b>,
    now: &'t Text<'b>,
}

type SwapVal = (usize, Vec<u8>);
type Swap = (usize, SwapVal);

impl Sides<'_, '_> {
    fn run_swap(
        &self,
        handle: u64,
        at: usize,
        old: &Record,
        new: Option<&Record>,
    ) -> Found<Option<Swap>> {
        let mine = self
            .own
            .records
            .get(at)
            .ok_or_else(|| format!("the polyline {handle:X} has no place in the file"))?;
        let old_run = self
            .was
            .handle_map
            .get(handle)
            .map_or(&[][..], |idx| self.was.run(idx));
        let new_run = self
            .now
            .handle_map
            .get(handle)
            .map_or(&[][..], |idx| self.now.run(idx));
        let members = old_run.len() == new_run.len()
            && old_run.iter().zip(new_run).all(|(a, b)| {
                self.was
                    .raw_same_shape(self.was.raw_tags(a), self.now, self.now.raw_tags(b))
            });
        if new.is_some_and(|new| {
            self.was
                .raw_alike(self.was.raw_tags(old), self.now, self.now.raw_tags(new))
        }) && members
        {
            return Ok(None);
        }
        let span = self
            .own
            .span_of(at)
            .ok_or_else(|| format!("the polyline {handle:X} has no place in the file"))?;
        let mut bytes = Vec::new();
        match new {
            None => {}
            Some(new)
                if self.was.raw_same_shape(
                    self.was.raw_tags(old),
                    self.now,
                    self.now.raw_tags(new),
                ) && members =>
            {
                let mine_tags = self.own.tags_of(mine);
                let old_tags = self.was.tags_of(old);
                let new_tags = self.now.tags_of(new);
                put(
                    &patched(&mine_tags, &old_tags, &new_tags),
                    self.own.end,
                    &mut bytes,
                );
                for member in self.own.run(at) {
                    put(
                        &renamed(&self.own.tags_of(member), &old_tags, &new_tags),
                        self.own.end,
                        &mut bytes,
                    );
                }
            }
            Some(new) if self.now.kind_bytes(new) == b"LWPOLYLINE" => {
                put(&self.now.tags_of(new), self.own.end, &mut bytes);
            }
            Some(_) => {
                return Err(format!(
                    "{handle:X} is a polyline of the old kind that this file keeps as one (a DXF older than 2000, or flagged vertices), so its shape cannot be changed here yet"
                ));
            }
        }
        Ok(Some((span.start, (span.end, bytes))))
    }

    fn added(
        &self,
        ahead: &BTreeMap<u64, u64>,
        before_next: u64,
        next_handle: u64,
    ) -> Found<(BTreeMap<usize, Vec<u8>>, u64)> {
        let mut fresh: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
        let (mut inside, mut run) = (None, false);
        let mut top = next_handle.saturating_sub(1);
        for record in &self.now.records {
            let Some(handle) = record.handle else {
                continue;
            };
            let word = self.now.kind_bytes(record);
            let own_run = run && matches!(word, b"VERTEX" | b"SEQEND");
            run = own_run;
            if own_run {
                top = top.max(handle);
            }
            if !matches!(word, b"VERTEX" | b"ATTRIB" | b"SEQEND") {
                let next = ahead
                    .get(&handle)
                    .and_then(|next| self.own.record_by_handle(*next));
                inside = next.map(|(_, next)| next.span_start);
            }
            let in_old = handle < before_next && self.was.handle_map.get(handle).is_some();
            if in_old || (handle >= next_handle && !own_run) {
                continue;
            }
            if self.own.handle_map.get(handle).is_some() {
                return Err(format!("the new handle {handle:X} is taken already"));
            }
            let home = self.now.home_name(record);
            let end = inside.or_else(|| self.own.end_at(home)).or_else(|| {
                let (section, _) = home.split_once('/')?;
                (section != "TABLES")
                    .then(|| self.own.end_at(section))
                    .flatten()
            });
            let at = end.ok_or_else(|| {
                format!(
                    "the file has no {home} table to add this to; save the drawing from AutoCAD first"
                )
            })?;
            put(
                &self.now.tags_of(record),
                self.own.end,
                fresh.entry(at).or_default(),
            );
            run = own_run || word == b"POLYLINE";
        }
        Ok((fresh, top))
    }
}

fn merge_header(
    sides: &Sides<'_, '_>,
    cuts: &mut BTreeMap<usize, SwapVal>,
    top_added: Option<u64>,
) -> Found<()> {
    let (own, was, now) = (sides.own, sides.was, sides.now);
    let mut header = Vec::new();
    let mut missing: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let mut changed = BTreeSet::new();
    for (&(var_id, code), span) in &now.vars {
        let Some(name) = now.var_names.get(usize::try_from(var_id).unwrap_or(0)) else {
            continue;
        };
        if name == "$HANDSEED" {
            continue;
        }
        let old_val = was
            .var_lookup
            .get(name)
            .and_then(|&id| was.vars.get(&(id, code)))
            .and_then(|old_span| var_value(was, old_span));
        if var_value(now, span) != old_val {
            changed.insert(var_id);
        }
    }
    for var_id in changed {
        let Some(name) = now.var_names.get(usize::try_from(var_id).unwrap_or(0)) else {
            continue;
        };
        let parts: Vec<_> = now
            .vars
            .iter()
            .filter(|((held, _), _)| *held == var_id)
            .filter_map(|((_, code), span)| {
                var_value(now, span).map(|bytes| (*code, bytes.to_vec()))
            })
            .collect();
        let Some(&own_var_id) = own.var_lookup.get(name) else {
            missing.insert(name.clone(), parts);
            continue;
        };
        for (code, new_val) in parts {
            let old_val = was
                .var_lookup
                .get(name)
                .and_then(|&id| was.vars.get(&(id, code)))
                .and_then(|span| var_value(was, span));
            if old_val == Some(new_val.as_slice()) {
                continue;
            }
            let mine = own.vars.get(&(own_var_id, code)).ok_or_else(|| {
                format!("the header variable {name} in this file lacks its group {code}")
            })?;
            header.push((mine.clone(), new_val));
        }
    }
    let heading = own.end_at("HEADER");
    if own.seed.is_none()
        && let Some(top) = top_added
        && heading.is_some()
    {
        let mut hex_buf = [0_u8; 16];
        let hex_bytes = format_hex_upper(top.saturating_add(1), &mut hex_buf);
        missing.insert("$HANDSEED".to_owned(), vec![(5, hex_bytes.to_vec())]);
    }
    let mut fresh_header = None;
    if let Some((name, _)) = missing.first_key_value() {
        let at =
            heading.ok_or_else(|| format!("the file has no HEADER section to keep {name} in"))?;
        let mut lines = Vec::new();
        for (name, values) in &missing {
            let mut tags = Vec::with_capacity(values.len() + 1);
            tags.push(Tag {
                code: 9,
                value: name.as_bytes(),
            });
            for (code, value) in values {
                tags.push(Tag { code: *code, value });
            }
            put(&tags, own.end, &mut lines);
        }
        fresh_header = Some((at, lines));
    }
    for (span, value) in header {
        cuts.insert(span.start, (span.end, value));
    }
    if let Some((at, lines)) = fresh_header {
        match cuts.get(&at).cloned() {
            Some((end, old)) => {
                let mut both = lines;
                both.extend(old);
                cuts.insert(at, (end, both));
            }
            None => {
                cuts.insert(at, (at, lines));
            }
        }
    }
    Ok(())
}

fn var_value<'b>(text: &Text<'b>, span: &Range<usize>) -> Option<&'b [u8]> {
    text.bytes.get(span.clone())
}

fn check_record(
    source: &Text<'_>,
    tags: &[Tag<'_>],
    handle: Option<u64>,
    word: &[u8],
) -> Found<()> {
    let Some(handle) = handle else {
        return Ok(());
    };
    let before = source.record_by_handle(handle).map(|(_, own)| own);
    let same = before.is_some_and(|own| {
        let old = source.raw_tags(own);
        old.len() == tags.len()
            && old
                .iter()
                .zip(tags)
                .all(|(&x, y)| x.code == y.code && equal(source.val_of(x), y.value))
    });
    if same {
        return Ok(());
    }
    let wrong = broken(tags, word).filter(|_| {
        before.is_none_or(|own| broken(&source.tags_of(own), source.kind_bytes(own)).is_none())
    });
    if let Some(wrong) = wrong {
        return Err(format!(
            "{} {:X} would not open again ({wrong}), so nothing was written; save the drawing as DWG and change that",
            shown(word),
            handle
        ));
    }
    Ok(())
}

fn sound(source: &Text<'_>, bytes: &[u8]) -> Found<()> {
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(BIN_ERR.to_owned());
    }
    let (mut at, mut records) = (0_usize, 0_usize);
    let (mut is_header, mut named, mut cur_var_handseed) = (false, false, false);
    let (mut cur_seed, mut max_handle, mut cur_handle) = (None, None, None);
    let mut cur_word: &[u8] = b"";
    let mut scratch: Vec<Tag<'_>> = Vec::with_capacity(64);
    while let Some((code_bytes, start, _)) = next_line(bytes, &mut at) {
        let Some((value, _, _)) = next_line(bytes, &mut at) else {
            break;
        };
        let code = parse_code(code_bytes, start)?;
        if code == 0 {
            if records > 0 {
                check_record(source, &scratch, cur_handle, cur_word)?;
            }
            records += 1;
            scratch.clear();
            scratch.push(Tag { code, value });
            let word = value.trim_ascii();
            if word == b"ENDSEC" {
                is_header = false;
                cur_var_handseed = false;
            }
            named = matches!(word, b"SECTION" | b"TABLE" | b"BLOCK");
            cur_word = word;
            cur_handle = None;
            continue;
        }
        if records == 0 {
            continue;
        }
        scratch.push(Tag { code, value });
        if code == 2 && named {
            named = false;
            if cur_word == b"SECTION" {
                is_header = value.trim_ascii() == b"HEADER";
            }
        }
        let own = if cur_word == b"DIMSTYLE" { 105 } else { 5 };
        if code == own
            && !is_header
            && cur_handle.is_none()
            && let Some(h) = hex(value)
        {
            cur_handle = Some(h);
            max_handle = Some(max_handle.map_or(h, |prev: u64| prev.max(h)));
        }
        if is_header {
            if code == 9 {
                cur_var_handseed = value.trim_ascii() == b"$HANDSEED";
            } else if code == 5 && cur_var_handseed {
                cur_seed = hex(value);
            }
        }
    }
    if records > 0 {
        check_record(source, &scratch, cur_handle, cur_word)?;
    }
    if records < 2 {
        return Err("this is not a DXF drawing".to_owned());
    }
    let new_seeded = match (cur_seed, max_handle) {
        (Some(seed), Some(top)) => top < seed,
        _ => true,
    };
    if seeded(source) && !new_seeded {
        return Err(
            "a handle would reach $HANDSEED, so nothing was written; save the drawing as DWG and change that"
                .to_owned(),
        );
    }
    Ok(())
}

pub(in crate::change) fn taken(bytes: &[u8]) -> Found<Vec<u64>> {
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(BIN_ERR.to_owned());
    }
    let (mut at, mut records) = (0_usize, 0_usize);
    let (mut is_section, mut is_sorted, mut own_seen) = (false, false, false);
    let mut out = Vec::with_capacity(bytes.len() / 256 + 16);
    while let Some((code_bytes, start, _)) = next_line(bytes, &mut at) {
        let Some((value, _, _)) = next_line(bytes, &mut at) else {
            break;
        };
        let code = parse_code(code_bytes, start)?;
        if code == 0 {
            records += 1;
            let word = value.trim_ascii();
            is_section = word == b"SECTION";
            is_sorted = word == b"SORTENTSTABLE";
            own_seen = false;
            continue;
        }
        if records == 0 || is_section {
            continue;
        }
        let key = is_sorted && code == 5 && own_seen;
        if code == 5 {
            own_seen = true;
        }
        if refers(code)
            && !key
            && let Some(handle) = hex(value)
        {
            out.push(handle);
        }
    }
    if records < 2 {
        return Err("this is not a DXF drawing".to_owned());
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

pub(in crate::change) fn left(bytes: &[u8], code: i32, name: &str) -> Found<Option<String>> {
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(BIN_ERR.to_owned());
    }
    let (mut at, mut records) = (0_usize, 0_usize);
    let (mut is_header, mut named, mut matched) = (false, false, false);
    let mut cur_kind: &[u8] = b"";
    let mut cur_handle: Option<u64> = None;
    let mut block_ok = code != 2;
    let (want_ascii, want_bytes) = (name.is_ascii(), name.as_bytes());
    while let Some((code_bytes, start, _)) = next_line(bytes, &mut at) {
        let Some((value, _, _)) = next_line(bytes, &mut at) else {
            break;
        };
        let cur_code = parse_code(code_bytes, start)?;
        if cur_code == 0 {
            if matched && block_ok {
                return Ok(Some(format!(
                    "{} {:X}",
                    shown(cur_kind),
                    cur_handle.unwrap_or(0)
                )));
            }
            records += 1;
            let word = value.trim_ascii();
            if word == b"ENDSEC" {
                is_header = false;
            }
            named = word == b"SECTION";
            cur_kind = word;
            cur_handle = None;
            matched = false;
            block_ok = code != 2 || matches!(word, b"INSERT" | b"BLOCK" | b"BLOCK_RECORD");
            continue;
        }
        if records == 0 {
            continue;
        }
        if cur_code == 2 && named {
            named = false;
            if cur_kind == b"SECTION" {
                is_header = value.trim_ascii() == b"HEADER";
            }
        }
        let own = if cur_kind == b"DIMSTYLE" { 105 } else { 5 };
        if cur_code == own && cur_handle.is_none() && !is_header {
            cur_handle = hex(value);
        }
        if block_ok
            && !matched
            && cur_code == code
            && if want_ascii {
                value.trim_ascii().eq_ignore_ascii_case(want_bytes)
            } else {
                shown(value).eq_ignore_ascii_case(name)
            }
        {
            matched = true;
        }
    }
    if records < 2 {
        return Err("this is not a DXF drawing".to_owned());
    }
    Ok((matched && block_ok).then(|| format!("{} {:X}", shown(cur_kind), cur_handle.unwrap_or(0))))
}

pub(in crate::change) fn splice(
    source: &[u8],
    before: &Made<'_>,
    after: &Made<'_>,
    ahead: &BTreeMap<u64, u64>,
) -> Found<Vec<u8>> {
    let (own, (was, now)) = rayon::join(
        || Text::read(source),
        || rayon::join(|| Text::read(before.bytes), || Text::read(after.bytes)),
    );
    let (own, was, now) = (own?, was?, now?);
    let sides = Sides {
        own: &own,
        was: &was,
        now: &now,
    };
    let mut swaps = BTreeMap::new();
    for (idx, old) in was.records.iter().enumerate() {
        let Some(handle) = old.handle else {
            continue;
        };
        if handle >= before.next || was.handle_map.get(handle) != Some(idx) {
            continue;
        }
        let new = (handle < after.next)
            .then(|| now.record_by_handle(handle).map(|(_, rec)| rec))
            .flatten();
        let mine_pair = own.record_by_handle(handle);
        if let Some((mine_idx, mine)) = mine_pair
            && own.kind_bytes(mine) == b"POLYLINE"
        {
            if let Some((start, swap)) = sides.run_swap(handle, mine_idx, old, new)? {
                swaps.insert(start, swap);
            }
            continue;
        }
        let Some((_, mine)) = mine_pair else {
            if new.is_some_and(|new| was.raw_alike(was.raw_tags(old), &now, now.raw_tags(new))) {
                continue;
            }
            return Err(format!(
                "the file holds no handle {handle:X}, so this change has no place in it; save the drawing as DXF 2000 or newer"
            ));
        };
        let mut bytes = Vec::new();
        match new {
            Some(new) if was.raw_alike(was.raw_tags(old), &now, now.raw_tags(new)) => continue,
            Some(new) => {
                let old_tags = was.tags_of(old);
                let new_tags = now.tags_of(new);
                let tags = if was.kind_bytes(old) == now.kind_bytes(new) {
                    patched(&own.tags_of(mine), &old_tags, &new_tags)
                } else {
                    new_tags
                };
                put(&tags, own.end, &mut bytes);
            }
            None => {}
        }
        swaps.insert(mine.span_start, (mine.span_end, bytes));
    }
    let (fresh, top) = sides.added(ahead, before.next, after.next)?;
    let added = after.next > before.next || !fresh.is_empty();
    let mut cuts = swaps;
    for (spot, mut bytes) in fresh {
        if let Some((end, old)) = cuts.get(&spot).cloned() {
            bytes.extend(old);
            cuts.insert(spot, (end, bytes));
        } else {
            cuts.insert(spot, (spot, bytes));
        }
    }
    merge_header(&sides, &mut cuts, added.then_some(top))?;
    if let Some(seed) = own.seed.as_ref().filter(|_| added) {
        let held = source.get(seed.clone()).and_then(hex).unwrap_or(0);
        if held <= top {
            let mut hex_buf = [0_u8; 16];
            let hex_bytes = format_hex_upper(top + 1, &mut hex_buf);
            cuts.insert(seed.start, (seed.end, hex_bytes.to_vec()));
        }
    }
    let mut removed = 0_usize;
    let mut inserted = 0_usize;
    for (start, (end, bytes)) in &cuts {
        removed = removed.saturating_add(end.saturating_sub(*start));
        inserted = inserted.saturating_add(bytes.len());
    }
    let mut out = Vec::with_capacity(
        source
            .len()
            .saturating_sub(removed)
            .saturating_add(inserted),
    );
    let mut at = 0_usize;
    for (start, (end, bytes)) in cuts {
        out.extend_from_slice(source.get(at..start).unwrap_or_default());
        out.extend_from_slice(&bytes);
        at = end;
    }
    out.extend_from_slice(own.bytes.get(at..).unwrap_or_default());
    sound(&own, &out)?;
    Ok(out)
}
