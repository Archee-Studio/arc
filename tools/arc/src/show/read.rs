mod inspect;
mod pick;
mod rows;
mod slice;
mod words;

use std::path::Path;

use arc_design::{Design, Fact, Library, Node, Spot, Value, bevel};
use arc_solid::Body;
use arc_syntax::Lines as _;
use arc_syntax::{Basis, Origin};
use serde::Serialize;

use crate::Outcome;
use crate::ask::next;
use crate::folder::find;
use crate::folder::find::Broken;
use crate::folder::project::{FsStore, LoadedProject, SolveMode, is_std, solve_library};
use crate::show::land::{landed, show};
use crate::show::steps::{order, whole};
use crate::show::weigh::{self, Found, MEASURED};
use crate::verify::under;
pub(crate) use inspect::{InspectArgs, impact_json, impact_text, sig_json, sig_text};
pub(crate) use pick::{Format, Pick, listed};
pub(crate) use rows::{Wish, rows};
pub(crate) use slice::{Fail, FilterArgs, filter_source, query, slice_lines};
pub(crate) use words::Words;

const NEAR: usize = 3;
const NON_ARC_EXTS: &[&str] = &[
    "json", "log", "md", "txt", "toml", "py", "csv", "yaml", "yml", "sh",
];

fn guard_non_arc(file: &str) -> Result<(), String> {
    if is_std(file) || file == "std" {
        return Ok(());
    }
    let ext = Path::new(file)
        .extension()
        .and_then(|raw| raw.to_str())
        .map(str::to_ascii_lowercase);
    if let Some(ext) = ext
        && NON_ARC_EXTS.contains(&ext.as_str())
    {
        return Err(format!(
            "{file} is not an Arc file (.arcl/.arql/.dxf/.dwg); inspect it with the native `read` tool\n"
        ));
    }
    Ok(())
}

fn edged(fact: &Fact) -> bool {
    let edge = |word: &str| fact.name.ends_with(word);
    (edge("chamfer") || edge("_mouth")) && bevel(&fact.value).is_some()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Prose {
    Hide,
    Show,
}

pub(crate) fn is_prose_fact(name: &str) -> bool {
    matches!(name, "about" | "source" | "signs" | "notes")
}

fn size(node: &Node, prose: Prose) -> String {
    let facts = node.facts.iter().filter(|fact| {
        if is_prose_fact(&fact.name) {
            return prose == Prose::Show && !matches!(fact.value, Value::Thing { .. });
        }
        !fact.hidden
            && (edged(fact)
                || !matches!(
                    fact.value,
                    Value::Thing { .. } | Value::Record(_) | Value::List(_)
                ))
    });
    facts
        .map(|fact| format!("{} = {}", fact.name, fact.value))
        .collect::<Vec<_>>()
        .join(", ")
}

fn tree(node: &Node, depth: usize, prose: Prose, out: &mut String) {
    let lead = "  ".repeat(depth);
    let copies = match node.poses.len() {
        0 | 1 => String::new(),
        count => format!(" x{count}"),
    };
    let same = if node.name == node.of {
        String::new()
    } else {
        format!(": {}", node.of)
    };
    let cut = if node.solid && node.cut { " (cut)" } else { "" };
    let sizes = size(node, prose);
    let gap = if sizes.is_empty() { "" } else { "  " };
    out.line(format_args!(
        "{lead}{}{same}{copies}{cut}{gap}{sizes}",
        node.name
    ));
    for child in &node.nodes {
        tree(child, depth + 1, prose, out);
    }
}

fn mentions(formula: &str, name: &str) -> bool {
    formula
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|word| word == name)
}

fn fact(design: &Design, node: &Node, fact: &Fact, file: &str) -> String {
    let mut out = format!("{}.{} = {}\n", node.path, fact.name, fact.value);
    let shown = fact.value.to_string();
    if fact.formula != shown {
        out.line(format_args!("  from  {}", fact.formula));
    }
    out.line(format_args!("  at    {}:{}", fact.file, fact.line));
    if let Some(Origin { basis, reason, .. }) = &fact.origin {
        out.line(format_args!("  {} \"{reason}\"", basis.text()));
    }
    for ground in design.under(&fact.rests) {
        let Origin { basis, reason, .. } = &ground.origin;
        out.line(format_args!(
            "  rests on  {} = {}, {} \"{reason}\"",
            ground.path,
            ground.value,
            basis.text()
        ));
    }
    let users = design.root.walk().flat_map(|user| {
        user.facts
            .iter()
            .filter(|other| {
                other.formula != MEASURED
                    && mentions(&other.formula, &fact.name)
                    && (other.file != fact.file || other.line != fact.line)
                    && !matches!(other.value, Value::Thing { .. })
                    && (user.path.starts_with(&node.path) || mentions(&other.formula, &node.name))
            })
            .map(move |other| format!("{}.{} = {}", user.path, other.name, other.value))
    });
    for user in users {
        out.line(format_args!("  used  {user}"));
    }
    let path = format!("{}.{}", node.path, fact.name);
    let own = fact
        .origin
        .as_ref()
        .map(|origin| (path.as_str(), &fact.value, origin.basis));
    let below = design
        .under(&fact.rests)
        .map(|ground| (ground.path.as_str(), &ground.value, ground.origin.basis));
    let unsure = own
        .into_iter()
        .chain(below)
        .filter(|(.., basis)| *basis == Basis::Assumed && next::can_change(file));
    let lines: Vec<String> = unsure
        .filter_map(|(path, value, _)| next::look_up(design, path, value))
        .collect();
    next::tell(&lines, &mut out);
    out
}

enum Seen<'d, 'r> {
    Fact(&'d Node, &'d Fact),
    Node(&'d Node),
    Nothing(&'d Node, &'r str),
    Within(&'d Node, &'d Fact, &'r str),
}

fn seek<'d, 'r>(root: &'d Node, rest: &'r str) -> Seen<'d, 'r> {
    let mut node = root;
    let mut steps = rest.split('.').filter(|step| !step.is_empty()).peekable();
    while let Some(step) = steps.next() {
        if let Some(child) = node.nodes.iter().find(|child| child.name == step) {
            node = child;
            continue;
        }
        return match node.facts.iter().find(|fact| fact.name == step) {
            Some(found) if steps.peek().is_none() => Seen::Fact(node, found),
            Some(Fact {
                value: Value::Thing { path, .. },
                ..
            }) if let Some(real) = root.walk().find(|real| real.path == *path) => {
                node = real;
                continue;
            }
            Some(found) => Seen::Within(node, found, steps.next().unwrap_or(step)),
            None => Seen::Nothing(node, step),
        };
    }
    Seen::Node(node)
}

fn kind_of<'d>(node: &'d Node, name: &str) -> Option<&'d str> {
    let child = node.nodes.iter().find(|child| child.name == name);
    child.map(|child| child.of.as_str())
}

pub(crate) fn steps(file: &str) -> Result<String, String> {
    guard_non_arc(file)?;
    let (design, bodies) = find::build(file, None)?;
    Ok(whole(&design, &order(&design, &bodies)))
}

pub(crate) fn steps_json(file: &str) -> Result<String, String> {
    guard_non_arc(file)?;
    let (design, bodies) = find::build(file, None)?;
    let text = serde_json::to_string(&order(&design, &bodies));
    text.map(|text| format!("{text}\n"))
        .map_err(|err| format!("{err}\n"))
}

#[derive(Serialize)]
struct Lost {
    problem: String,
    fix: String,
}

fn elsewhere(root: &Node, name: &str) -> Vec<String> {
    let mut found: Vec<String> = root
        .walk()
        .filter(|node| node.fact(name).is_some())
        .map(|node| format!("{}.{name}", node.path))
        .collect();
    found.sort_by_key(|path| (path.matches('.').count(), path.len()));
    found.truncate(NEAR);
    found
}

impl Lost {
    fn of(design: &Design, node: &Node, step: &str, rest: &str) -> Self {
        let children = node.nodes.iter().map(|child| child.name.as_str());
        let mut names: Vec<&str> = children
            .chain(node.facts.iter().map(|fact| fact.name.as_str()))
            .collect();
        names.sort_unstable();
        names.dedup();
        let last = rest.rsplit('.').next().unwrap_or(step);
        let same = elsewhere(&design.root, last);
        let fix = if !same.is_empty() {
            format!("did you mean `{}`?", same.join("` or `"))
        } else {
            let (shown, total) = crate::suggest::available_list(step, names.iter().copied());
            let avail = crate::suggest::format_available(&shown, total);
            if let Some(near) = crate::suggest::best(step, names.iter().copied()) {
                format!("did you mean `{}.{near}`? (available: {avail})", node.path)
            } else {
                format!("it has {avail}")
            }
        };
        Self {
            problem: format!("`{}` has no `{step}`", node.path),
            fix,
        }
    }

    fn within(node: &Node, fact: &Fact, step: &str, file: &str) -> Self {
        let whole = format!("{}.{}", node.path, fact.name);
        let keys: Vec<&str> = match &fact.value {
            Value::Record(rows) => rows.iter().map(|(name, _)| name.as_str()).collect(),
            Value::Number(_)
            | Value::Text(_)
            | Value::Flag(_)
            | Value::List(_)
            | Value::Thing { .. } => Vec::new(),
        };
        let problem = if keys.contains(&step) {
            format!("`{whole}` is read whole, not key by key")
        } else {
            format!("`{whole}` has no `{step}`")
        };
        let holds = if keys.is_empty() {
            String::new()
        } else {
            format!("; it holds {}", keys.join(", "))
        };
        Self {
            problem,
            fix: format!("`arc read {file} {whole}` prints all of it{holds}"),
        }
    }

    fn shown(&self) -> String {
        format!("{}\n    fix: {}\n", self.problem, self.fix)
    }
}

fn branch(
    (design, bodies, found): (&Design, &[Body], &Found),
    node: &Node,
    tell: Tell,
    prose: Prose,
) -> String {
    let mut out = String::new();
    tree(node, 0, prose, &mut out);
    if node.path == design.root.path {
        let middle = found
            .com
            .map(|[x, y, z]| arc_solid::V3::new(x, y, z))
            .or(found.middle);
        if let Some(at) = middle {
            out.line(format_args!(
                "centre of mass [{:.2}, {:.2}, {:.2}] mm",
                at.x + 0.0,
                at.y + 0.0,
                at.z + 0.0
            ));
        }
        if tell == Tell::Why
            && let Some(tensor) = found.inertia
        {
            out.line(format_args!(
                "inertia [{:.6}, {:.6}, {:.6}, {:.6}, {:.6}, {:.6}] kg*m^2",
                tensor.ixx + 0.0,
                tensor.iyy + 0.0,
                tensor.izz + 0.0,
                tensor.ixy + 0.0,
                tensor.ixz + 0.0,
                tensor.iyz + 0.0
            ));
        }
        for note in &found.notes {
            out.line(format_args!("note: {note}"));
        }
    }
    let piece = bodies.iter().any(|body| under(&node.path, &body.path));
    if bodies.len() == 1 || piece {
        show(&landed(design, bodies, &node.path), &mut out);
    } else if bodies.len() > 1 && node.path == design.root.path {
        out.line(format_args!(
            "name a part to see where its holes and solids landed"
        ));
    }
    if tell == Tell::Why {
        for found in node.facts.iter().filter(|fact| {
            (prose == Prose::Show || !is_prose_fact(&fact.name))
                && !matches!(fact.value, Value::Thing { .. })
                && fact.value.to_string() != fact.formula
        }) {
            out.line(format_args!(
                "{} = {}  from {}",
                found.name, found.value, found.formula
            ));
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tell {
    Value,
    Tree,
    Why,
}

fn brief(node: &Node, prose: Prose) -> String {
    let mut out = String::new();
    tree(node, 0, prose, &mut out);
    let rest = out.strip_prefix(node.name.as_str()).unwrap_or(&out);
    format!("{}{rest}", node.path)
}

type Asked = (String, String);

struct Model {
    root: String,
    design: Design,
    bodies: Vec<Body>,
    found: Found,
}

impl Model {
    fn build(
        library: &Library,
        root: &str,
        asked: &[Asked],
        swaps: &[(Spot, f64)],
    ) -> Result<Self, Broken> {
        let (mut design, _) = solve_library(library, Some(root), swaps, SolveMode::Light)?;
        crate::gap::follow::followed(&mut design)?;
        let needs_bodies = asked
            .iter()
            .filter(|(own, _)| own == root)
            .any(|(_, rest)| match seek(&design.root, rest) {
                Seen::Fact(..) | Seen::Within(..) => false,
                Seen::Node(_) => true,
                Seen::Nothing(_, step) => {
                    matches!(step, "mass" | "volume" | "area" | "com" | "inertia")
                }
            });
        if !needs_bodies {
            return Ok(Self {
                root: root.to_owned(),
                design,
                bodies: Vec::new(),
                found: Found::default(),
            });
        }
        let (mut design, bodies) = solve_library(library, Some(root), swaps, SolveMode::Full)?;
        crate::gap::follow::followed(&mut design)?;
        let rests = asked.iter().filter(|(own, _)| own == root);
        let heavy = rests.filter_map(|(_, rest)| match seek(&design.root, rest) {
            Seen::Fact(..) | Seen::Within(..) => None,
            Seen::Node(node) | Seen::Nothing(node, _) => Some(node.path.clone()),
        });
        let heavy: Vec<String> = heavy.collect();
        let found = weigh::fill_under(&mut design, &bodies, &heavy);
        Ok(Self {
            root: root.to_owned(),
            design,
            bodies,
            found,
        })
    }

    fn say(&self, rest: &str, file: &str, tell: Tell, prose: Prose) -> Result<String, String> {
        match seek(&self.design.root, rest) {
            Seen::Fact(node, fact) if tell == Tell::Value => {
                Ok(format!("{}.{} = {}\n", node.path, fact.name, fact.value))
            }
            Seen::Node(node) if tell == Tell::Value => Ok(brief(node, prose)),
            Seen::Fact(node, found) => Ok(fact(&self.design, node, found, file)),
            Seen::Node(node) => Ok(branch(
                (&self.design, &self.bodies, &self.found),
                node,
                tell,
                prose,
            )),
            Seen::Nothing(node, step) => Err(Lost::of(&self.design, node, step, rest).shown()),
            Seen::Within(node, fact, step) => Err(Lost::within(node, fact, step, file).shown()),
        }
    }
}

fn models(
    file: &str,
    paths: &[String],
    params: Option<&str>,
) -> Result<(Vec<Asked>, Vec<Model>), Broken> {
    guard_non_arc(file).map_err(Broken::Plain)?;
    let project = LoadedProject::load(Path::new(file), &[], &FsStore)?;
    let library = project.library(file)?;
    let last = library.files.last();
    let main = last.and_then(|loaded| loaded.file.parts.get(loaded.main()?));
    let name = main.map_or("", |part| part.name.text.as_str());
    let known = |head: &str| {
        last.is_some_and(|loaded| loaded.file.parts.iter().any(|part| part.name.text == head))
    };
    let split = |wanted: &str| {
        let (head, rest) = wanted.split_once('.').unwrap_or((wanted, ""));
        if known(head) {
            (head.to_owned(), rest.to_owned())
        } else {
            (name.to_owned(), wanted.to_owned())
        }
    };
    let asked: Vec<Asked> = if paths.is_empty() {
        vec![split(name)]
    } else {
        paths.iter().map(|path| split(path)).collect()
    };
    let param_part = match asked.first() {
        Some((first, _)) if asked.iter().all(|(root, _)| root == first) => Some(first.as_str()),
        _ => None,
    };
    let swaps = match params {
        Some(source) => {
            crate::tune::params::load(&library, param_part, source).map_err(Broken::Plain)?
        }
        None => Vec::new(),
    };
    let mut models: Vec<Model> = Vec::new();
    for (root, _) in &asked {
        if models.iter().all(|model| model.root != *root) {
            models.push(Model::build(&library, root, &asked, &swaps)?);
        }
    }
    Ok((asked, models))
}

pub(crate) fn read(
    file: &str,
    paths: &[String],
    tell: Tell,
    params: Option<&str>,
    prose: Prose,
) -> Outcome {
    guard_non_arc(file)?;
    if paths.is_empty() && is_std(file) {
        let project =
            LoadedProject::load(Path::new(file), &[], &FsStore).map_err(|err| err.shown())?;
        return Ok((project.read_text(file).unwrap_or_default(), true));
    }
    let tell = match paths.len() {
        0 => Tell::Tree,
        1 => Tell::Why,
        _ => tell,
    };
    let (asked, models) = models(file, paths, params).map_err(Broken::shown)?;
    let (mut out, mut answered) = (String::new(), false);
    for (root, rest) in &asked {
        let Some(model) = models.iter().find(|model| model.root == *root) else {
            continue;
        };
        match model.say(rest, file, tell, prose) {
            Ok(text) => {
                out.push_str(&text);
                answered = true;
            }
            Err(wrong) => out.push_str(&wrong),
        }
    }
    if !answered {
        return Err(out);
    }
    Ok((out, true))
}
