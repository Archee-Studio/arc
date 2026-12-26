use std::io::Cursor;
use std::ops::Range;
use std::path::Path;

use acadrust::tables::{LineType, LineTypeElement};
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, Handle};
use arc_cad::Ink;

use super::Inked;

const BINARY: &[u8] = b"AutoCAD Binary DXF";

fn told(err: impl std::fmt::Display) -> String {
    err.to_string()
}

fn dwg(path: &Path) -> bool {
    path.extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("dwg"))
}

struct Pair {
    code: i32,
    at: usize,
    value: Range<usize>,
}

fn line(text: &[u8], from: usize) -> Option<(Range<usize>, usize)> {
    let rest = text.get(from..).filter(|rest| !rest.is_empty())?;
    let long = rest.iter().position(|byte| *byte == b'\n');
    let long = long.unwrap_or(rest.len());
    let cut = rest.get(..long)?;
    let cut = cut.strip_suffix(b"\r").unwrap_or(cut);
    Some((from..from + cut.len(), from + long + 1))
}

fn pairs(text: &[u8]) -> Vec<Pair> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some((code, next)) = line(text, at) {
        let Some((value, end)) = line(text, next) else {
            break;
        };
        let code = text
            .get(code)
            .and_then(|code| std::str::from_utf8(code).ok());
        let code = code.and_then(|code| code.trim().parse().ok());
        let end = end.min(text.len());
        out.push(Pair {
            code: code.unwrap_or(-1),
            at,
            value,
        });
        at = end;
    }
    out
}

struct File {
    text: Vec<u8>,
    pairs: Vec<Pair>,
}

impl File {
    fn new(text: Vec<u8>) -> Self {
        let pairs = pairs(&text);
        Self { text, pairs }
    }

    fn value(&self, pair: &Pair) -> &[u8] {
        self.text
            .get(pair.value.clone())
            .unwrap_or(&[])
            .trim_ascii()
    }

    fn is(&self, index: usize, code: i32, value: &str) -> bool {
        self.pairs.get(index).is_some_and(|pair| {
            pair.code == code && self.value(pair).eq_ignore_ascii_case(value.as_bytes())
        })
    }

    fn find(&self, from: usize, rows: &[(i32, &str)]) -> Option<usize> {
        (from..self.pairs.len()).find(|index| {
            let all = rows.iter().enumerate();
            all.into_iter()
                .all(|(step, (code, value))| self.is(index + step, *code, value))
        })
    }

    fn section(&self, name: &str) -> Option<(usize, usize)> {
        let start = self.find(0, &[(0, "SECTION"), (2, name)])? + 2;
        Some((start, self.find(start, &[(0, "ENDSEC")])?))
    }

    fn lines(&self) -> Option<(usize, usize)> {
        let (start, end) = self.section("TABLES")?;
        let from = self.find(start, &[(0, "TABLE"), (2, "LTYPE")])?;
        let to = self.find(from, &[(0, "ENDTAB")])?;
        (to < end).then_some((from, to))
    }

    fn handle(&self, pair: &Pair) -> Option<u64> {
        let value = std::str::from_utf8(self.value(pair)).ok()?;
        u64::from_str_radix(value, 16).ok()
    }

    fn top(&self) -> u64 {
        let own = self
            .pairs
            .iter()
            .filter(|pair| matches!(pair.code, 5 | 105));
        own.filter_map(|pair| self.handle(pair)).max().unwrap_or(0)
    }
}

fn dashes(ink: Ink, doc: &CadDocument) -> LineType {
    let parts: &[f64] = if ink == Ink::Center {
        &[31.75, -6.35, 6.35, -6.35]
    } else {
        &[12.7, -6.35]
    };
    let name = if ink == Ink::Center {
        "CENTER"
    } else {
        "DASHED"
    };
    let size = if doc.header.insertion_units == 1 {
        1.0 / 25.4
    } else {
        1.0
    };
    let mut line = LineType::new(name);
    name.clone_into(&mut line.description);
    for part in parts {
        line.add_element(if *part > 0.0 {
            LineTypeElement::dash(part * size)
        } else {
            LineTypeElement::space(-part * size)
        });
    }
    line.pattern_length = parts.iter().map(|part| part.abs() * size).sum();
    line
}

struct Make {
    old: bool,
    home: Handle,
    first: u64,
    end: &'static [u8],
}

impl Make {
    fn row(&self, out: &mut Vec<u8>, code: i32, value: &[u8]) {
        out.extend(format!("{code:>3}").bytes());
        out.extend(self.end);
        out.extend(value);
        out.extend(self.end);
    }

    fn taken(&self, made: &File, (from, to): (usize, usize), names: Option<&[String]>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut index = from;
        while index < to {
            let next =
                (index + 1..to).find(|next| made.pairs.get(*next).is_some_and(|p| p.code == 0));
            let next = next.unwrap_or(to);
            let rows = made.pairs.get(index..next).unwrap_or(&[]);
            let value = |code: i32| rows.iter().find(|pair| pair.code == code);
            let keep = names.map_or_else(
                || {
                    self.old
                        || value(5)
                            .and_then(|pair| made.handle(pair))
                            .is_some_and(|handle| handle >= self.first)
                },
                |names| {
                    value(2).is_some_and(|pair| {
                        let name = made.value(pair);
                        names.iter().any(|own| own.as_bytes() == name)
                    })
                },
            );
            if keep {
                self.copied(&mut out, made, rows, names.is_none().then_some(self.home));
            }
            index = next;
        }
        out
    }

    fn copied(&self, out: &mut Vec<u8>, made: &File, rows: &[Pair], mut home: Option<Handle>) {
        for pair in rows {
            if self.old && matches!(pair.code, 5 | 100 | 330 | 370 | 420 | 440) {
                continue;
            }
            if pair.code == 330
                && let Some(home) = home.take()
            {
                let home = format!("{:X}", home.value());
                self.row(out, 330, home.as_bytes());
            } else {
                let raw = made.text.get(pair.value.clone()).unwrap_or(&[]);
                self.row(out, pair.code, raw);
            }
        }
    }
}

fn spliced(text: Vec<u8>, doc: &CadDocument, inked: Inked) -> Result<Vec<u8>, String> {
    let file = File::new(text);
    let crlf = file.text.windows(2).take(400).any(|two| two == b"\r\n");
    let old = doc.version == DxfVersion::AC1009 || doc.version == DxfVersion::Unknown;
    let seed = file.find(0, &[(9, "$HANDSEED")]).map(|index| index + 1);
    let seed = seed.and_then(|index| file.pairs.get(index));
    let known = seed.and_then(|pair| file.handle(pair)).unwrap_or(0);
    let first = known.max(file.top() + 1).max(0x100);
    let make = Make {
        old,
        home: doc.header.model_space_block_handle,
        first,
        end: if crlf { b"\r\n" } else { b"\n" },
    };
    let mut temp = CadDocument::with_version(doc.version);
    temp.header.code_page.clone_from(&doc.header.code_page);
    let mut next = first;
    let names: Vec<LineType> = inked.lines.iter().map(|ink| dashes(*ink, doc)).collect();
    let called: Vec<String> = names.iter().map(|line| line.name.clone()).collect();
    for mut line in names {
        line.handle = Handle::new(next);
        next += 1;
        temp.line_types.add_or_replace(line);
    }
    for mut entity in inked.entities {
        entity.common_mut().handle = Handle::new(next);
        next += 1;
        temp.add_entity(entity).map_err(told)?;
    }
    let next = next.max(temp.next_handle());
    let writer = DxfWriter::new(&temp);
    let writer = if old {
        writer.with_version(DxfVersion::AC1009)
    } else {
        writer
    };
    let made = File::new(writer.write_to_vec().map_err(told)?);
    let lost = || "the file has no list of entities".to_owned();
    let from = made.section("ENTITIES").ok_or_else(lost)?;
    let fresh = make.taken(&made, from, None);
    let (_, to) = file.section("ENTITIES").ok_or_else(lost)?;
    let mut edits: Vec<(Range<usize>, Vec<u8>)> = Vec::new();
    let place = |index: usize| file.pairs.get(index).map(|pair| pair.at);
    let to = place(to).ok_or_else(lost)?;
    edits.push((to..to, fresh));
    if !called.is_empty() {
        let (from, to) = made.lines().ok_or_else(lost)?;
        let fresh = make.taken(&made, (from + 1, to), Some(&called));
        let home = file.lines().and_then(|(_, to)| place(to));
        let home = home.ok_or_else(|| "the file has no table of line types".to_owned())?;
        edits.push((home..home, fresh));
    }
    if let Some(pair) = seed {
        edits.push((pair.value.clone(), format!("{next:X}").into_bytes()));
    }
    edits.sort_by_key(|(range, _)| range.start);
    let mut out = Vec::with_capacity(file.text.len() + 4096);
    let mut at = 0;
    for (range, fresh) in edits {
        out.extend(file.text.get(at..range.start).unwrap_or(&[]));
        out.extend(fresh);
        at = range.end;
    }
    out.extend(file.text.get(at..).unwrap_or(&[]));
    Ok(out)
}

pub(super) fn written(path: &Path, doc: &mut CadDocument, inked: Inked) -> Result<Vec<u8>, String> {
    let text = std::fs::read(path).map_err(told)?;
    if !dwg(path) && !text.starts_with(BINARY) {
        return spliced(text, doc, inked);
    }
    for ink in &inked.lines {
        let mut line = dashes(*ink, doc);
        line.handle = doc.allocate_handle();
        doc.line_types.add(line).map_err(told)?;
    }
    for entity in inked.entities {
        doc.add_entity(entity).map_err(told)?;
    }
    if dwg(path) {
        let mut out = Cursor::new(Vec::new());
        DwgWriter::write_to_writer(&mut out, doc).map_err(told)?;
        Ok(out.into_inner())
    } else {
        DxfWriter::new_binary(doc).write_to_vec().map_err(told)
    }
}

pub(super) fn counted(path: &Path, bytes: &[u8]) -> Result<usize, String> {
    let bytes = Cursor::new(bytes.to_vec());
    let doc = if dwg(path) {
        DwgReader::from_stream(bytes).read().map_err(told)?
    } else {
        let reader = DxfReader::from_reader(bytes).map_err(told)?;
        reader.read().map_err(told)?
    };
    let count = doc.model_space_entities().count();
    Ok(count)
}
