use std::collections::BTreeSet;

use arc_compiler::air::{Digest, SemVer};
use arc_compiler::check::CompiledUnit;
use arc_compiler::emit::{Compiled, PackageSummary, SolvedParam};
use arc_compiler::link::{WorkspacePolicy, link_machine};
use arc_kernel::units::Dims;
use arc_machine::{Machine, MachineError, nearest};
use arc_paper::parts_list;
use arc_sys::format::{File, Format, Made, Shelf, Wish, Work, names, pick};

use crate::error::ApiError;

pub type Asked = (Format, Option<&'static str>);

#[must_use]
pub fn formats() -> Vec<Format> {
    let mut rows = Vec::new();
    rows.extend(arc_paper::FORMATS);
    rows.extend(arc_cad::mcad::FORMATS);
    rows.extend(arc_compiler::emit::FORMATS);
    rows
}

pub fn asked(rows: &[Format], name: &str) -> Result<Asked, String> {
    match pick(rows, name) {
        Some((row, setting)) if row.write.is_some() => Ok((*row, setting)),
        Some((row, _)) => Err(format!("arc reads `{}` and does not write it", row.name)),
        None => {
            let writes: Vec<Format> = rows.iter().filter(|row| row.write.is_some()).copied().collect();
            let known = names(&writes);
            let words = writes.iter().flat_map(|row| row.endings.iter().copied());
            let near = nearest(name, known.iter().map(String::as_str).chain(words))
                .and_then(|near| pick(&writes, near).map(|(row, set)| match set {
                    Some(set) => format!("{}-{set}", row.name),
                    None => row.name.to_owned(),
                }))
                .map_or_else(String::new, |near| format!("; did you mean `{near}`?"));
            let plain: Vec<&str> = writes.iter().map(|row| row.name).collect();
            Err(format!("no format `{name}`{near}\n  arc writes {}", plain.join(", ")))
        }
    }
}

pub fn write_all(
    jobs: &[Asked],
    name: &str,
    wish: &Wish,
    shelf: &Shelf,
) -> Result<Vec<(&'static str, Made)>, String> {
    let mut out: Vec<(&'static str, Made)> = Vec::new();
    let mut paths = BTreeSet::new();
    let mut done: Vec<(&str, Option<&str>)> = Vec::new();
    for (row, setting) in jobs {
        if done.contains(&(row.name, *setting)) {
            continue;
        }
        done.push((row.name, *setting));
        let write = row.write.ok_or_else(|| format!("arc does not write `{}`", row.name))?;
        let work = Work {
            name,
            setting: *setting,
            wish,
            shelf,
        };
        let mut made = write(&work)?;
        if let Some(query) = wish.focus.as_deref().filter(|_| !made.focused) {
            made.notes.push(format!("{} cannot show only `{query}`; it holds everything", row.name));
        }
        for File { path, .. } in &made.files {
            if !paths.insert(path.clone()) {
                return Err(format!("two formats write the same file `{path}`; build them one at a time"));
            }
        }
        out.push((row.name, made));
    }
    Ok(out)
}

pub fn stage(
    name: &str,
    unit: &CompiledUnit,
    policy: &WorkspacePolicy,
    solved: Result<Machine, MachineError>,
) -> Result<(Digest, Shelf), ApiError> {
    let pack = solved.as_ref().ok().map(Machine::pack);
    let linked = link_machine(&[unit.packet.bytes.as_slice()], policy, pack)?;
    let digest = linked.world_digest;
    let missing = match &solved {
        Ok(_) | Err(MachineError::Empty(_)) => None,
        Err(why) => Some(why.to_string()),
    };
    let compiled = Compiled {
        design_name: name.to_owned(),
        packages: vec![PackageSummary {
            name: name.to_owned(),
            version: SemVer::new(0, 1, 0),
            seal_id: unit.seal_id,
            body_id: unit.body_id,
        }],
        linked,
        parts: solved.as_ref().map(parts_list).unwrap_or_default(),
        missing,
        solved_params: solved.as_ref().map(sizes).unwrap_or_default(),
        wat_functions: Vec::new(),
    };
    let mut shelf = Shelf::default();
    let _held = shelf.put(compiled);
    match solved {
        Ok(machine) => {
            let _held = shelf.put(machine);
        }
        Err(why) => shelf.miss(why.to_string()),
    }
    Ok((digest, shelf))
}

fn sizes(machine: &Machine) -> Vec<SolvedParam> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for node in machine.design.root.walk() {
        for fact in node.facts.iter().filter(|fact| !fact.hidden) {
            let Some(size) = fact.value.number().filter(|size| size.base.is_finite()) else {
                continue;
            };
            let [length, mass, time, heat, angle] = size.dims;
            let plain = |name: &str| {
                name.replace(|letter: char| !letter.is_ascii_alphanumeric(), "_").to_ascii_lowercase()
            };
            let own = format!("{}.{}", node.path, fact.name);
            let mut name = own.clone();
            let mut turn = 2_usize;
            while !seen.insert(plain(&name)) {
                name = format!("{own}.{turn}");
                turn = turn.saturating_add(1);
            }
            out.push(SolvedParam {
                name,
                value: size.base,
                unit: size.unit.clone().unwrap_or_default(),
                dims: Dims([length, mass, time, 0, heat, 0, 0, angle]),
            });
        }
    }
    out
}
