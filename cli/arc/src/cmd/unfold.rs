use std::fmt::Write as _;

use arc_machine::{Join, Machine, Node, Value};
use arc_sys::fs::Fs;

use crate::args::GlobalOpts;
use crate::error::DriveError;
use crate::files::join_path;
use crate::render::{CliOutput, OutputFormat, json_escape};

const WIDTH: u32 = 900;
const SIZES: usize = 12;
const CUTS: usize = 8;

enum Json {
    Text(String),
    Number(usize),
    List(Vec<Json>),
    Object(Vec<(&'static str, Json)>),
}

impl Json {
    fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    fn write(&self, out: &mut String) {
        match self {
            Self::Text(text) => out.push_str(&json_escape(text)),
            Self::Number(number) => out.push_str(&number.to_string()),
            Self::List(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Self::Object(fields) => {
                out.push('{');
                for (index, (name, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(&json_escape(name));
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }
}

struct Page<'a> {
    node: &'a Node,
    on: Vec<String>,
    cuts: Vec<&'a Node>,
}

fn bare(path: &str) -> &str {
    path.split('#').next().unwrap_or(path)
}

fn under(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
}

fn owns(node: &Node) -> bool {
    !node.pieces.is_empty() || node.nodes.iter().any(|child| (child.solid || child.fused) && !child.cut)
}

fn inside_part(machine: &Machine, path: &str) -> bool {
    let root = &machine.design.root;
    let mut at = String::new();
    let mut names = path.split('.').peekable();
    let mut parts = Vec::new();
    while let Some(name) = names.next() {
        if names.peek().is_none() {
            break;
        }
        if !at.is_empty() {
            at.push('.');
        }
        at.push_str(name);
        parts.push(at.clone());
    }
    parts
        .iter()
        .filter(|prefix| prefix.as_str() != root.path)
        .any(|prefix| root.find(strip_root(root, prefix)).is_some_and(owns))
}

fn strip_root<'a>(root: &Node, path: &'a str) -> &'a str {
    path.strip_prefix(root.path.as_str())
        .map_or(path, |rest| rest.trim_start_matches('.'))
}

fn pages(machine: &Machine) -> Vec<Page<'_>> {
    let design = &machine.design;
    let mut pages: Vec<Page<'_>> = Vec::new();
    let mut loose: Vec<(&Node, Vec<String>)> = Vec::new();
    for step in &design.order {
        let path = bare(&step.path);
        let Some(node) = design.root.find(strip_root(&design.root, path)) else {
            continue;
        };
        if node.cut {
            loose.push((node, step.on.clone()));
            continue;
        }
        if inside_part(machine, path) || !(node.solid || owns(node)) {
            continue;
        }
        pages.push(Page {
            node,
            on: step.on.iter().map(|on| bare(on).to_owned()).collect(),
            cuts: Vec::new(),
        });
    }
    for (cut, on) in loose {
        let host = cut.host.clone().or_else(|| on.first().cloned()).unwrap_or_default();
        let host = bare(&host);
        let at = pages
            .iter()
            .enumerate()
            .filter(|(_, page)| under(host, &page.node.path))
            .max_by_key(|(_, page)| page.node.path.len())
            .map(|(index, _)| index);
        if let Some(page) = at.and_then(|index| pages.get_mut(index)) {
            page.cuts.push(cut);
        }
    }
    if pages.is_empty() && owns(&design.root) {
        pages.push(Page {
            node: &design.root,
            on: Vec::new(),
            cuts: Vec::new(),
        });
    }
    pages
}

fn copies(machine: &Machine, path: &str) -> usize {
    let root = &machine.design.root;
    let mut node = root;
    let mut count = node.poses.len().max(1);
    for name in strip_root(root, path).split('.').filter(|name| !name.is_empty()) {
        let Some(next) = node.nodes.iter().find(|child| child.name == name) else {
            break;
        };
        count = count.saturating_mul(next.poses.len().max(1));
        node = next;
    }
    count
}

fn mm(value: f64) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0").map_or(text.clone(), str::to_owned)
}

fn place(machine: &Machine, page: &Page<'_>) -> Option<(String, String)> {
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    for body in &machine.bodies {
        for leaf in &body.leaves {
            let mine = under(&leaf.path, &page.node.path);
            if !mine || leaf.cut {
                continue;
            }
            let (a, b) = (leaf.bounds.low, leaf.bounds.high);
            for (axis, (lo, hi)) in [(a.x, b.x), (a.y, b.y), (a.z, b.z)].into_iter().enumerate() {
                if let (Some(l), Some(h)) = (low.get_mut(axis), high.get_mut(axis)) {
                    *l = l.min(lo);
                    *h = h.max(hi);
                }
            }
        }
    }
    if !low.iter().all(|value| value.is_finite()) {
        return None;
    }
    let names = ["x", "y", "z"];
    let at: Vec<String> = low
        .iter()
        .zip(&high)
        .zip(names)
        .map(|((lo, hi), _)| mm((lo + hi) / 2.0))
        .collect();
    let size: Vec<String> = low
        .iter()
        .zip(&high)
        .zip(names)
        .map(|((lo, hi), _)| mm(hi - lo))
        .collect();
    Some((
        format!("centre ({}) mm along x, y, z", at.join(", ")),
        format!("{} mm along x, y, z", size.join(" x ")),
    ))
}

fn way(join: &Join) -> &'static str {
    match join.kind {
        arc_compiler::syntax::JoinKind::On => "sits on",
        arc_compiler::syntax::JoinKind::In => "sits in",
        arc_compiler::syntax::JoinKind::Chain => "lies on the axis with",
    }
}

fn said(value: &Value) -> String {
    match value {
        Value::Number(number) => match number.angle() {
            Some(rad) => format!("{} deg", mm(rad.to_degrees())),
            None => value.to_string(),
        },
        Value::List(items) => format!("[{}]", items.iter().map(said).collect::<Vec<_>>().join(", ")),
        other => other.to_string(),
    }
}

fn option_words(name: &str, value: &Value) -> String {
    let shown = said(value);
    match name {
        "centred" => if value.flag() == Some(true) { "centred on the face".to_owned() } else { "not centred".to_owned() },
        "front" | "back" | "left" | "right" | "top" | "bottom" => {
            format!("{shown} from the {name} side of the host to its centre")
        }
        "at" => format!("{shown} along the host, from its middle"),
        "across" => format!("{shown} across the host, from its middle"),
        "lift" => format!("{shown} off the face"),
        "round" => format!("cast in one piece, round {shown}"),
        "r" => format!("ring of radius {shown}"),
        "count" => format!("{shown} in the ring"),
        "around" => format!("first at {shown} around"),
        "grid" => format!("grid {shown}"),
        "step" => format!("step {shown}"),
        "mirror" => format!("a second copy mirrored in plane {shown}"),
        other => format!("{other} {shown}"),
    }
}

fn typed(value: &Value) -> bool {
    matches!(value, Value::Number(_))
        || matches!(value, Value::List(items) if items.iter().any(typed))
}

fn joins(machine: &Machine, node: &Node) -> Vec<(String, Vec<String>, bool)> {
    let mut found = Vec::new();
    for owner in machine.design.root.walk() {
        for join in &owner.joins {
            let mine = join
                .targets
                .iter()
                .any(|target| bare(&format!("{}.{target}", owner.path)) == node.path);
            if mine {
                found.push(told(owner, join));
            }
        }
    }
    found
}

fn told(owner: &Node, join: &Join) -> (String, Vec<String>, bool) {
    let hosts: Vec<String> = join
        .hosts
        .iter()
        .map(|host| format!("{}.{host}", owner.path))
        .collect();
    let options: Vec<String> = join
        .options
        .iter()
        .map(|(name, value)| option_words(name, value))
        .collect();
    let numbers = join.options.values().any(typed);
    let line = if matches!(join.kind, arc_compiler::syntax::JoinKind::Chain) {
        let targets: Vec<String> = join.targets.iter().map(|name| format!("{}.{name}", owner.path)).collect();
        format!("lies one after the other along the axis with {}", targets.join(", "))
    } else if hosts.is_empty() {
        way(join).to_owned()
    } else {
        format!("{} {}", way(join), hosts.join(", "))
    };
    (line, options, numbers)
}

fn group_joins(machine: &Machine, node: &Node) -> Vec<(String, String, Vec<String>, bool)> {
    let mut found = Vec::new();
    let mut group = node.path.as_str();
    while let Some((above, _)) = group.rsplit_once('.') {
        group = above;
        if group == machine.design.root.path {
            break;
        }
        for owner in machine.design.root.walk() {
            for join in &owner.joins {
                let full = |name: &String| format!("{}.{name}", owner.path);
                let targets = join.targets.iter().map(full).any(|path| under(&path, group));
                let held = join.hosts.iter().map(full).any(|path| under(&path, group));
                if targets && !held && !join.hosts.is_empty() {
                    let (line, options, numbers) = told(owner, join);
                    let one = (group.to_owned(), line, options, numbers);
                    if !found.contains(&one) {
                        found.push(one);
                    }
                }
            }
        }
        if !found.is_empty() {
            break;
        }
    }
    found
}

fn facts_of(node: &Node) -> (Vec<String>, Vec<String>, Vec<String>, Option<String>) {
    let mut sizes = Vec::new();
    let mut fits = Vec::new();
    let mut per = Vec::new();
    let mut material = None;
    for fact in node.facts.iter().filter(|fact| !fact.hidden) {
        if fact.name == "material" {
            material = fact.value.text().map(str::to_owned);
        } else if let Value::Number(number) = &fact.value {
            let text = format!("{} = {}", fact.name, said(&fact.value));
            if number.fit.is_some() {
                fits.push(text.clone());
            }
            sizes.push(text);
        }
        if let Some(why) = &fact.per {
            per.push(format!("{}: {why}", fact.name));
        }
    }
    if let Some(why) = &node.per {
        per.insert(0, why.clone());
    }
    (sizes, fits, per, material)
}

fn lines(items: &[String]) -> Json {
    Json::List(items.iter().map(|item| Json::text(item.clone())).collect())
}

fn page_json(machine: &Machine, page: &Page<'_>, at: usize, picture: &str, short: &str) -> Json {
    let node = page.node;
    let count = copies(machine, &node.path);
    let (sizes, fits, per, material) = facts_of(node);
    let joined = joins(machine, node);
    let (centre, size) = place(machine, page).unzip();
    let title = if count > 1 {
        format!("{count} x {short}")
    } else {
        short.to_owned()
    };
    let mut text = format!("{title} ({})\n", node.path);
    if !node.of.is_empty() && node.of != node.name {
        let _written = writeln!(text, "Part: {}", node.of);
    }
    let mut how = Vec::new();
    let mut options: Vec<String> = Vec::new();
    let mut numbers = false;
    let mut group_note = String::new();
    for (line, own, typed) in &joined {
        how.push(line.clone());
        options.extend(own.iter().cloned());
        numbers = numbers || *typed;
    }
    if joined.is_empty() {
        let above = group_joins(machine, node);
        if !page.on.is_empty() {
            how.push(format!("stands on {}", page.on.join(", ")));
        } else if above.is_empty() {
            how.push("the first thing placed".to_owned());
        }
        for (group, line, own, typed) in &above {
            how.push(format!("first of its group `{group}`, which {line}"));
            options.extend(own.iter().cloned());
            numbers = numbers || *typed;
            group_note = format!("the group `{group}` is ");
        }
    }
    if numbers {
        let _written = writeln!(text, "Placed: {group_note}by numbers typed in the design: {}", options.join(", "));
    } else if !options.is_empty() {
        let _written = writeln!(text, "Placed: {group_note}by touching, no number typed: {}", options.join(", "));
    }
    let _written = writeln!(text, "Joined: {}", how.join("; "));
    if let (Some(centre), Some(size)) = (&centre, &size) {
        let _written = writeln!(text, "Where: {centre}; box {size}");
    }
    if let Some(material) = &material {
        let _written = writeln!(text, "Material: {material}");
    }
    if !sizes.is_empty() {
        let _written = writeln!(text, "Sizes: {}", sizes.iter().take(SIZES).cloned().collect::<Vec<_>>().join(", "));
    }
    if !fits.is_empty() {
        let _written = writeln!(text, "Fits: {}", fits.join(", "));
    }
    if !per.is_empty() {
        let _written = writeln!(text, "Per: {}", per.join("; "));
    }
    let cuts: Vec<String> = page
        .cuts
        .iter()
        .map(|cut| cut.path.strip_prefix(&format!("{}.", node.path)).unwrap_or(&cut.path).to_owned())
        .collect();
    if !cuts.is_empty() {
        let more = cuts.len().saturating_sub(CUTS);
        let tail = if more > 0 { format!(" and {more} more") } else { String::new() };
        let shown: Vec<String> = cuts.iter().take(CUTS).cloned().collect();
        let _written = writeln!(text, "Cuts and holes ({}): {}{tail}", cuts.len(), shown.join(", "));
    }
    let mut fields = vec![
        ("name", Json::text(node.name.clone())),
        ("path", Json::text(node.path.clone())),
        ("part", Json::text(node.of.clone())),
        ("count", Json::Number(count)),
        ("joined", lines(&how)),
    ];
    if !options.is_empty() {
        let by = if numbers { "numbers typed in the design" } else { "touching" };
        fields.push((
            "placed",
            Json::Object(vec![("by", Json::text(by)), ("how", lines(&options))]),
        ));
    }
    if let (Some(centre), Some(size)) = (centre, size) {
        fields.push(("where", Json::text(centre)));
        fields.push(("box", Json::text(size)));
    }
    if let Some(material) = material {
        fields.push(("material", Json::text(material)));
    }
    fields.push(("sizes", lines(&sizes)));
    fields.push(("fits", lines(&fits)));
    fields.push(("per", lines(&per)));
    fields.push(("cuts", lines(&cuts)));
    Json::Object(vec![
        ("id", Json::text(format!("{:02}", at + 1))),
        ("title", Json::text(title)),
        ("text", Json::text(text.trim_end().to_owned())),
        ("picture", Json::text(picture.to_owned())),
        ("facts", Json::Object(fields)),
    ])
}

fn shortest(all: &[&str], path: &str) -> String {
    let names: Vec<&str> = path.split('.').collect();
    for take in 1..=names.len() {
        let tail = names.get(names.len() - take..).unwrap_or_default().join(".");
        let twins = all.iter().filter(|other| {
            let theirs: Vec<&str> = other.split('.').collect();
            theirs.len() >= take && theirs.get(theirs.len() - take..).unwrap_or_default().join(".") == tail
        });
        if twins.count() == 1 {
            return tail;
        }
    }
    path.to_owned()
}

fn slug(name: &str) -> String {
    let text: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    text.trim_matches('-').to_owned()
}

pub fn cmd_unfold(
    fs: &mut dyn Fs,
    file: &str,
    out: Option<&str>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    if !file.ends_with(".arcl") {
        return Err(DriveError::Usage(format!(
            "`{file}` is not an .arcl file; use `arc show FILE.arcl --unfold`"
        )));
    }
    let machine = crate::sheet::machine(fs, file)?;
    let pages = pages(&machine);
    if pages.is_empty() {
        return Err(DriveError::Usage(format!(
            "`{file}` places nothing, so there are no pages; give it a part that joins things"
        )));
    }
    let groups: Vec<Vec<String>> = pages
        .iter()
        .map(|page| {
            std::iter::once(page.node.path.clone())
                .chain(page.cuts.iter().map(|cut| cut.path.clone()))
                .collect()
        })
        .collect();
    let pictures = arc_paper::flip::pictures(&machine.bodies, &groups, WIDTH)?;
    let stem = file.rsplit('/').next().unwrap_or(file).trim_end_matches(".arcl");
    let folder = out.map_or_else(|| format!("{stem}.unfold"), str::to_owned);
    let paths: Vec<&str> = pages.iter().map(|page| page.node.path.as_str()).collect();
    let mut entries = Vec::new();
    for (at, (page, picture)) in pages.iter().zip(&pictures).enumerate() {
        let short = shortest(&paths, page.node.path.as_str());
        let name = format!("{:02}-{}.png", at + 1, slug(&short));
        fs.write_atomic(&join_path(&folder, &name), picture)?;
        entries.push(page_json(&machine, page, at, &name, &short));
    }
    let book = Json::Object(vec![
        ("file", Json::text(file.to_owned())),
        ("order", Json::text("made")),
        ("pages", Json::List(entries)),
    ]);
    let mut text = String::new();
    book.write(&mut text);
    text.push('\n');
    fs.write_atomic(&join_path(&folder, "pages.json"), text.as_bytes())?;
    let said = format!("{file}: {} pages in {folder}\n", pages.len());
    if global.format == OutputFormat::Json {
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"file\":{},\"folder\":{},\"pages\":{}}}\n",
            json_escape(file),
            json_escape(&folder),
            pages.len()
        )));
    }
    Ok(CliOutput::ok(said))
}
