mod index;
mod tight;

use std::path::{Path, PathBuf};

use arc_design::{Design, Node, Value};
use arc_solid::Body;
use arc_syntax::Lines as _;

use super::Form;
use super::encoded;
use super::keep;
use super::laid;
use super::parts::{Bought, Found, alone, found};
use super::source;
use super::stock::{Spec, hinted, spec};
use super::write::models_cached;
use crate::Outcome;
use crate::folder::cache::render as render_cache;
use crate::folder::find;
use crate::gap::unchecked;
use crate::show::owed;
use crate::verify::{Detail, Keep, Only, Show, verify_with};

pub(crate) struct Order {
    pub(crate) quantity: Option<u32>,
    pub(crate) date: Option<String>,
    pub(crate) place: Option<String>,
}

struct Made {
    number: String,
    count: usize,
    spec: Spec,
    roughness: Option<String>,
    general: Option<String>,
    tightest: Option<String>,
    files: Vec<String>,
}

struct Buy {
    designation: String,
    standard: Option<String>,
    count: usize,
}

struct Pack {
    name: String,
    made: Vec<Made>,
    bought: Vec<Buy>,
    assembly: Vec<String>,
    open: Vec<Open>,
}

const MARK: &str = "request.txt";
const DRAWINGS: &str = "drawings";

fn verified(file: &str) -> Result<(Design, Vec<Body>), String> {
    let folder = Path::new(file).parent().unwrap_or(Path::new(""));
    let folder = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    let beside = |name: &String| folder.join(name).to_string_lossy().into_owned();
    let rules: Vec<String> = unchecked::ruled(folder).iter().map(beside).collect();
    let show = Show {
        policy: crate::verify::Policy::default(),
        json: false,
        only: &[Only::Fail],
        detail: Detail::Slim,
    };
    let checked = verify_with(file, &rules, None, show, None, Keep::Built)
        .map_err(crate::folder::find::Broken::shown)?;
    if checked.pass
        && let Some(built) = checked.built
    {
        return Ok(built);
    }
    let mut said = String::new();
    for problem in &checked.failed {
        problem.show(&mut said, "fix: ");
    }
    Err(format!(
        "{said}no package written: a workshop must not get drawings of a design that fails\n    fix: repair each failure above, then `arc verify {file}`\n",
    ))
}

fn cleared(to: &Path) -> Result<(), String> {
    let said = |err: std::io::Error| format!("{} cannot be used: {err}\n", to.display());
    let used = to.exists() && std::fs::read_dir(to).map_err(said)?.next().is_some();
    if used && !to.join(MARK).is_file() {
        return Err(format!(
            "{} holds other files\n    fix: give -o an empty or new folder\n",
            to.display()
        ));
    }
    let drawings = to.join(DRAWINGS);
    if drawings.exists() {
        std::fs::remove_dir_all(&drawings).map_err(said)?;
    }
    std::fs::create_dir_all(&drawings).map_err(said)
}

fn dxf_dimension_count(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.lines().map(str::trim);
    let mut in_entities = false;
    let mut saw_section = false;
    let mut count = 0usize;
    while let (Some(code), Some(val)) = (lines.next(), lines.next()) {
        if code == "0" {
            saw_section = val == "SECTION";
            if val == "ENDSEC" {
                in_entities = false;
            } else if in_entities && val == "DIMENSION" {
                count += 1;
            }
        } else if saw_section && code == "2" {
            in_entities = val == "ENTITIES";
            saw_section = false;
        } else {
            saw_section = false;
        }
    }
    count
}

fn dims_suppressed(node: &Node) -> bool {
    matches!(node.hint("cad", "dims"), Some(Value::Flag(false)))
}

fn guard_dxf_dimensions(stem: &str, design: &Design, bytes: &[u8]) -> Result<(), String> {
    if dims_suppressed(&design.root) {
        return Ok(());
    }
    if dxf_dimension_count(bytes) == 0 {
        return Err(format!(
            "{DRAWINGS}/{stem}.dxf has 0 DIMENSION entities while `cad.dims` is not false\n    fix: inspect `{}` views/dims (or set `cad.dims = false` if intentionally undimensioned) and re-run `arc render --package`\n",
            design.file
        ));
    }
    Ok(())
}

fn write(to: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    let at = to.join(name).to_string_lossy().into_owned();
    keep(&at, bytes).map_err(|err| format!("{at} cannot be written: {err}\n"))
}

fn safe(name: &str) -> String {
    let odd = |c: char| !(c.is_alphanumeric() || "-_.".contains(c));
    name.replace(odd, "_")
}

fn drawn(
    to: &Path,
    stem: &str,
    (design, bodies): (&Design, &[Body]),
) -> Result<(Option<String>, Vec<String>), String> {
    let named = source::named(&design.file, design);
    let shelf = render_cache::open();
    let base = shelf
        .as_ref()
        .and_then(|_| render_cache::sheet_base(design, bodies, named.as_deref()));
    let flat_forms = [(Form::Pdf, "pdf"), (Form::Dxf, "dxf")];
    let mut cached_flat: [Option<Vec<u8>>; 2] = [None, None];
    let mut cached_tight: Option<Option<String>> = None;
    if let (Some(shelf), Some(base)) = (shelf.as_ref(), base.as_deref()) {
        for (slot, (form, _)) in cached_flat.iter_mut().zip(flat_forms) {
            let key = render_cache::entry_key("flat", base, form.ending());
            *slot = shelf.get(&key).map(|entry| entry.bytes);
        }
        let tight_key = render_cache::entry_key("flat", base, "tight");
        cached_tight = shelf
            .get(&tight_key)
            .map(|entry| entry.notes.into_iter().next());
    }
    let need_sheet = cached_flat.iter().any(Option::is_none) || cached_tight.is_none();
    let tightest = if need_sheet {
        let (sheet, notes) = laid((design, bodies), named)?;
        let about = format!("{} at scale {}", sheet.name, sheet.scale);
        let lost_a_size = notes.iter().any(arc_cad::Note::lost_a_size);
        let note_lines: Vec<String> = notes.into_iter().map(|note| note.0).collect();
        for (slot, (form, _)) in cached_flat.iter_mut().zip(flat_forms) {
            if slot.is_none() {
                let bytes = encoded(&sheet, form)?;
                if let (Some(shelf), Some(base)) = (shelf.as_ref(), base.as_deref()) {
                    let key = render_cache::entry_key("flat", base, form.ending());
                    shelf.put(&render_cache::Kept {
                        key: &key,
                        bytes: &bytes,
                        about: &about,
                        notes: &note_lines,
                        lost_a_size,
                    });
                }
                *slot = Some(bytes);
            }
        }
        let found_tight = tight::tightest(&sheet);
        if cached_tight.is_none()
            && let (Some(shelf), Some(base)) = (shelf.as_ref(), base.as_deref())
        {
            let tight_key = render_cache::entry_key("flat", base, "tight");
            let tight_notes: Vec<String> = found_tight.iter().cloned().collect();
            shelf.put(&render_cache::Kept {
                key: &tight_key,
                bytes: &[],
                about: &about,
                notes: &tight_notes,
                lost_a_size,
            });
        }
        found_tight
    } else {
        cached_tight.flatten()
    };
    let mut files = Vec::new();
    for ((_, end), maybe_bytes) in flat_forms.into_iter().zip(cached_flat) {
        let name = format!("{DRAWINGS}/{stem}.{end}");
        let bytes = maybe_bytes.ok_or_else(|| format!("{name} was not made\n"))?;
        if end == "dxf" {
            guard_dxf_dimensions(stem, design, &bytes)?;
        }
        write(to, &name, &bytes)?;
        files.push(name);
    }
    let (solids, _) = models_cached(design, bodies, &[Form::Step], super::StepMode::Plain)?;
    let name = format!("{DRAWINGS}/{stem}.step");
    for bytes in solids {
        write(to, &name, &bytes)?;
    }
    files.push(name);
    Ok((tightest, files))
}

fn number(part: &Design, item: usize) -> String {
    let title = part.root.hint("cad", "title");
    let given = title.and_then(|title| title.field("number")?.text());
    given.map_or_else(|| format!("{item:02}"), str::to_owned)
}

fn part(
    to: &Path,
    (whole, design): (&Design, &Design),
    sole: Option<(&Design, &[Body])>,
    one: &Found<'_>,
    item: usize,
) -> Result<Made, String> {
    let mut spec = spec(design, one, 0.0);
    let (part, own) = if let Some((part, bodies)) = sole {
        spec.name.clone_from(&design.root.name);
        (part.clone(), bodies.to_vec())
    } else {
        let Some(found) = alone(whole, &spec.name, item, one)? else {
            return Err(format!("`{}` cannot be drawn alone\n", spec.name));
        };
        found
    };
    let number = number(&part, item);
    let stem = safe(&format!("{number}_{}", spec.name));
    let (tightest, files) = drawn(to, &stem, (&part, &own))?;
    Ok(Made {
        number,
        count: one.count,
        roughness: hinted(&part.root, "roughness").or_else(|| hinted(&part.root, "finish")),
        general: hinted(&part.root, "general"),
        tightest,
        spec,
        files,
    })
}

fn standard(node: &Node) -> Option<String> {
    let about = node.fact("standard").or_else(|| node.fact("about"))?;
    let words: Vec<&str> = about.text()?.split([' ', ',', ';', '(', ')']).collect();
    let body = ["ISO", "DIN", "GOST", "TCVN", "EN", "ANSI", "JIS"];
    let cited = words.windows(2).filter_map(|pair| match pair {
        [who, number] if body.contains(who) && number.starts_with(|c: char| c.is_ascii_digit()) => {
            Some(format!("{who} {}", number.trim_end_matches(['.', ':'])))
        }
        _ => None,
    });
    let cited: Vec<String> = cited.collect();
    (!cited.is_empty()).then(|| cited.join(", "))
}

fn buy(one: &Bought<'_>) -> Buy {
    let text = |name: &str| one.node.fact(name).and_then(Value::text);
    let code = text("code").unwrap_or("");
    let designation = text("name").map_or_else(
        || format!("{} {code}", one.node.of.replace('_', " ")),
        str::to_owned,
    );
    Buy {
        designation,
        standard: standard(one.node),
        count: one.count,
    }
}

struct Open {
    what: String,
    on: Vec<String>,
    fix: String,
}

fn open(design: &Design, bodies: &[Body]) -> Vec<Open> {
    let mut out: Vec<Open> = Vec::new();
    for sheet in owed::every(design, bodies) {
        let main = bodies.len() > 1 && sheet.name == design.root.path;
        let wanted = |kind: &str| !main || ["fit", "size"].contains(&kind);
        for gap in sheet.owed.into_iter().filter(|gap| wanted(gap.kind)) {
            match out.iter_mut().find(|one| one.what == gap.what) {
                Some(one) => one.on.push(sheet.name.clone()),
                None => out.push(Open {
                    what: gap.what,
                    on: vec![sheet.name.clone()],
                    fix: gap.fix,
                }),
            }
        }
    }
    out
}

fn pack(to: &Path, (whole, bodies): (&Design, &[Body])) -> Result<Pack, String> {
    let mut raw = whole.clone();
    crate::gap::follow::followed(&mut raw)?;
    let mut design = whole.clone();
    find::finish(None, None, &mut design, bodies)?;
    let (made, left) = found(&raw.root, bodies);
    let sole = (bodies.len() < 2).then_some((&design, bodies));
    let indexed: Vec<(usize, &_)> = made.iter().enumerate().collect();
    let (made_res, assembly_res) = crate::pool::join(
        || {
            crate::pool::try_map_lpt(
                &indexed,
                |(_, one)| one.body.leaves.len(),
                |&(at, one)| part(to, (whole, &raw), sole, one, at + 1),
            )
        },
        || {
            if sole.is_some() {
                Ok(Vec::new())
            } else {
                drawn(to, "assembly", (&design, bodies)).map(|(_, notes)| notes)
            }
        },
    );
    Ok(Pack {
        name: design.root.name.clone(),
        made: made_res?,
        bought: left.iter().map(buy).collect(),
        assembly: assembly_res?,
        open: open(&design, bodies),
    })
}

pub(crate) fn package(file: &str, order: &Order, out: Option<String>) -> Outcome {
    let to = out.map_or_else(
        || {
            let stem = Path::new(file).with_extension("");
            PathBuf::from(format!("{}-package", stem.display()))
        },
        PathBuf::from,
    );
    let (whole, bodies) = verified(file)?;
    cleared(&to)?;
    let pack = pack(&to, (&whole, &bodies))?;
    write(&to, "index.html", index::page(&pack, order).as_bytes())?;
    write(&to, "parts.csv", index::made(&pack, order).as_bytes())?;
    write(&to, "bought.csv", index::bought(&pack, order).as_bytes())?;
    write(&to, MARK, index::letter(&pack, order).as_bytes())?;
    let mut text = String::new();
    text.line(format_args!(
        "{}: {} made parts with PDF, DXF and STEP, {} bought lines; open index.html, send with {MARK}",
        to.display(),
        pack.made.len(),
        pack.bought.len()
    ));
    if !pack.open.is_empty() {
        text.line(format_args!(
            "{} points a workshop will ask about are on the first page; clear them and write it again:",
            pack.open.len()
        ));
        for one in &pack.open {
            text.line(format_args!("{} on {}", one.what, one.on.join(", ")));
            text.line(format_args!("    fix: {}", one.fix));
        }
    }
    Ok((text, true))
}

#[cfg(test)]
#[path = "package.test.rs"]
mod tests;
