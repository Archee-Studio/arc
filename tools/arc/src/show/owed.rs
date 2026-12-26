use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use arc_cad::Lack;
use arc_design::Design;
use arc_solid::Body;
use arc_syntax::Lines as _;
use serde::Serialize;

use crate::folder::cache::laid;
use crate::show::render;

const SHOWN: usize = 6;
const NAMED: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Gap {
    pub(crate) kind: &'static str,
    pub(crate) what: String,
    pub(crate) fix: String,
}

impl From<arc_cad::Gap> for Gap {
    fn from(gap: arc_cad::Gap) -> Self {
        Self {
            kind: gap.lack.name(),
            what: gap.what,
            fix: gap.fix,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Sheet {
    pub(crate) name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) paper: Option<String>,
    pub(crate) owed: Vec<Gap>,
}

fn compact_cad_fix(what: &str, fix: &str) -> String {
    let Some(list) = fix.strip_prefix("a drawing knows ") else {
        return fix.to_owned();
    };
    let mut known: Vec<&str> = list
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    if known.len() <= 3 {
        return fix.to_owned();
    }
    let asked = what
        .split_once(".cad.")
        .and_then(|(_, rest)| rest.split('`').next())
        .unwrap_or("");
    let mut picks: Vec<&str> = Vec::with_capacity(3);
    while picks.len() < 3 && !asked.is_empty() {
        let Some(best) = arc_syntax::nearest_within(asked, known.iter().copied(), 3) else {
            break;
        };
        picks.push(best);
        known.retain(|name| *name != best);
    }
    if picks.is_empty() {
        return "run `arc --skill sheet` for valid cad hints".to_owned();
    }
    let suggestions = picks
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("did you mean {suggestions}? (run `arc --skill sheet` for all cad hints)")
}

fn note(text: &str) -> Gap {
    let (what, fix) = text.split_once("; ").unwrap_or((text, ""));
    Gap {
        kind: Lack::Note.name(),
        what: what.to_owned(),
        fix: compact_cad_fix(what, fix),
    }
}

fn laid_from(
    sheet: &arc_cad::Sheet,
    notes: &[arc_cad::Note],
    out: &mut Vec<Gap>,
) -> Option<String> {
    let told: Vec<&str> = sheet.told.iter().filter_map(arc_cad::Told::say).collect();
    let owed: Vec<Gap> = sheet.owed.iter().cloned().map(Gap::from).collect();
    let notes = notes.iter().filter(|note| !told.contains(&note.0.as_str()));
    let notes = notes.map(|one| note(&one.0));
    out.extend(notes.filter(|note| !owed.iter().any(|gap| gap.what == note.what)));
    out.extend(owed);
    Some(sheet.name.clone()).filter(|name| !name.is_empty())
}

pub(crate) fn owed(design: &Design, bodies: &[Body]) -> Vec<Gap> {
    let found = arc_cad::gaps(design, bodies).into_iter();
    found.map(Gap::from).collect()
}

pub(crate) fn gaps(design: &Design, bodies: &[Body]) -> Vec<Sheet> {
    if design.root.fact("cad").is_none() {
        return Vec::new();
    }
    every(design, bodies)
}

pub(crate) fn every(design: &Design, bodies: &[Body]) -> Vec<Sheet> {
    if bodies.is_empty() {
        return Vec::new();
    }
    let (main, parts) = crate::pool::join(
        || {
            let mut owed = owed(design, bodies);
            let laid = laid::compose(design, bodies);
            let paper = laid_from(&laid.0, &laid.1, &mut owed);
            Sheet {
                name: design.root.path.clone(),
                paper,
                owed,
            }
        },
        || {
            render::owed(design, bodies)
                .into_iter()
                .map(|(name, owed)| Sheet {
                    name,
                    paper: None,
                    owed,
                })
                .collect::<Vec<_>>()
        },
    );
    std::iter::once(main).chain(parts).collect()
}

struct Row<'s> {
    what: &'s str,
    fix: &'s str,
    sheets: Vec<String>,
}

fn rows(sheets: &[Sheet]) -> Vec<Row<'_>> {
    let mut out: Vec<Row<'_>> = Vec::new();
    for sheet in sheets {
        let name = sheet.paper.as_ref().map_or_else(
            || sheet.name.clone(),
            |paper| format!("{} {paper}", sheet.name),
        );
        for gap in &sheet.owed {
            match out.iter_mut().find(|row| row.what == gap.what) {
                Some(row) => row.sheets.push(name.clone()),
                None => out.push(Row {
                    what: &gap.what,
                    fix: &gap.fix,
                    sheets: vec![name.clone()],
                }),
            }
        }
    }
    out
}

fn line<'s>(row: &Row<'s>, out: &mut String, last: &mut &'s str) {
    match row.sheets.as_slice() {
        [one] => out.line(format_args!("  {one}: {}", row.what)),
        many => {
            let named = many.iter().take(NAMED).map(String::as_str);
            let more = many.len().saturating_sub(NAMED);
            let more = if more == 0 {
                String::new()
            } else {
                format!(" and {more} more")
            };
            out.line(format_args!(
                "  {} on {} sheets: {}{more}",
                row.what,
                many.len(),
                named.collect::<Vec<_>>().join(", ")
            ));
        }
    }
    if !row.fix.is_empty() && row.fix != *last {
        out.line(format_args!("    fix: {}", row.fix));
    }
    *last = row.fix;
}

pub(crate) fn keep_in(
    text: &str,
    prefix: &str,
    base: &std::path::Path,
    env_scratch: Option<&std::ffi::OsStr>,
) -> Option<String> {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    let name = format!("{prefix}-{:016x}.txt", hasher.finish());
    let custom = env_scratch
        .filter(|val| !val.is_empty())
        .map(|val| std::path::PathBuf::from(val).join("arc"));
    if let Some(dir) = custom
        && std::fs::create_dir_all(&dir).is_ok()
    {
        let path = dir.join(&name);
        if std::fs::write(&path, text).is_ok() {
            return Some(path.display().to_string());
        }
    }
    let in_workspace = base.join("scratch").is_dir()
        || base.join("design").is_dir()
        || base.join("Arc.toml").is_file();
    if in_workspace {
        let dir = base.join("scratch").join("arc");
        if std::fs::create_dir_all(&dir).is_ok() {
            let path = dir.join(&name);
            if std::fs::write(&path, text).is_ok() {
                return Some(format!("scratch/arc/{name}"));
            }
        }
    }
    let dir = std::env::temp_dir().join("arc");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(name);
    std::fs::write(&path, text).ok()?;
    Some(path.display().to_string())
}

pub(crate) fn keep(text: &str, prefix: &str) -> Option<String> {
    let env_scratch = std::env::var_os("ARC_SCRATCH_DIR");
    keep_in(
        text,
        prefix,
        std::path::Path::new("."),
        env_scratch.as_deref(),
    )
}

pub(crate) fn show(sheets: &[Sheet], out: &mut String) {
    if sheets.is_empty() {
        return;
    }
    let rows = rows(sheets);
    let owing = sheets.iter().filter(|sheet| !sheet.owed.is_empty()).count();
    let clear = sheets.len() - owing;
    let sheet = |count: usize| if count == 1 { "sheet" } else { "sheets" };
    if rows.is_empty() {
        out.line(format_args!(
            "sheets: {clear} {} nothing",
            if clear == 1 {
                "sheet owes"
            } else {
                "sheets owe"
            }
        ));
        return;
    }
    let mut all = String::new();
    let mut last = "";
    for row in &rows {
        line(row, &mut all, &mut last);
    }
    let count: usize = sheets.iter().map(|sheet| sheet.owed.len()).sum();
    let head = format!(
        "sheets: {count} owed on {owing} of {} {}, not shown yet",
        sheets.len(),
        sheet(sheets.len())
    );
    if rows.len() <= SHOWN {
        out.line(format_args!("{head}"));
        out.push_str(&all);
        return;
    }
    let kept = keep(&format!("{head}\n{all}"), "owed");
    let place = kept.map_or_else(
        || "`arc verify --json` lists all of them".to_owned(),
        |path| format!("all of them are in {path}"),
    );
    out.line(format_args!("{head}; {place}"));
    let mut last = "";
    for row in rows.iter().take(SHOWN) {
        line(row, out, &mut last);
    }
    let rest = rows.get(SHOWN..).unwrap_or_default();
    let mut groups: Vec<(&str, usize)> = Vec::new();
    for row in rest {
        let key = if row.fix.is_empty() {
            row.what
        } else {
            row.fix
        };
        match groups.iter_mut().find(|(known, _)| *known == key) {
            Some((_, count)) => *count += row.sheets.len(),
            None => groups.push((key, row.sheets.len())),
        }
    }
    groups.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    out.line(format_args!(
        "  ... and {} more lines like these ({} fix groups):",
        rest.len(),
        groups.len()
    ));
    for (fix, count) in groups.iter().take(4) {
        out.line(format_args!("    {count}x {fix}"));
    }
}

#[cfg(test)]
#[path = "owed.test.rs"]
mod tests;
