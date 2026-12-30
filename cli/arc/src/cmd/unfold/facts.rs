use std::fmt::Write as _;

use arc_kernel::solid::V3;
use arc_machine::{Machine, Node, Value};

use super::changed::{Change, What};
use super::join::{self, Names, Told, mm, said};
use super::json::Json;
use super::kinds::{Kind, Kinds};
use super::rules::{Rules, Said};
use super::things::{Thing, centre_of, strip_root, under};

const SIZES: usize = 12;
const CUTS: usize = 8;
const SPOTS: usize = 12;
const RULES: usize = 10;

pub(super) struct Book<'a> {
    pub machine: &'a Machine,
    pub things: &'a [Thing<'a>],
    pub kinds: &'a Kinds,
    pub names: Vec<String>,
    pub rules: Rules<'a>,
    pub pages: &'a [&'a [usize]],
}

pub(super) struct Sheet<'a> {
    pub at: usize,
    pub members: &'a [usize],
    pub picture: &'a str,
    pub change: Option<&'a Change>,
}

pub(super) const SAME_STD: &str = concat!(
    "Both versions are built with the standard parts of Arc ",
    env!("CARGO_PKG_VERSION"),
    ", so a change of the standard parts since then does not show."
);

impl Sheet<'_> {
    fn json(&self, title: String, path: String, text: &str, fields: Vec<(&'static str, Json)>) -> Json {
        let text = match self.change.filter(|_| self.at == 0) {
            Some(_) => format!("{SAME_STD}\n{text}"),
            None => text.to_owned(),
        };
        Json::Object(vec![
            ("id", Json::text(format!("{:02}", self.at + 1))),
            ("title", Json::text(title)),
            ("path", Json::text(path)),
            ("text", Json::text(text.trim_end().to_owned())),
            ("picture", Json::text(self.picture.to_owned())),
            ("facts", Json::Object(fields)),
        ])
    }
}

#[derive(Default)]
struct Facts {
    sizes: Vec<String>,
    fits: Vec<String>,
    per: Vec<String>,
}

fn plain(name: &str) -> String {
    let mut letters = name.replace('_', " ").chars().collect::<Vec<_>>();
    if let Some(first) = letters.first_mut() {
        *first = first.to_ascii_uppercase();
    }
    letters.into_iter().collect()
}

pub(super) fn names(things: &[Thing<'_>], kinds: &Kinds) -> Vec<String> {
    let name = |(at, thing): (usize, &Thing<'_>)| {
        let own = kinds.tally(&[at]).into_iter().next().map(|kind| kind.name);
        own.filter(|name| !name.is_empty()).unwrap_or_else(|| plain(&thing.node.name))
    };
    things.iter().enumerate().map(name).collect()
}

pub(super) fn title(kinds: &[Kind]) -> String {
    let counted = |count: usize, name: &str| if count > 1 { format!("{count} x {name}") } else { name.to_owned() };
    let Some((lead, rest)) = kinds.split_first() else {
        return String::new();
    };
    let mut text = counted(lead.count, &lead.name);
    if !rest.is_empty() {
        let each = rest.iter().all(|one| one.count == lead.count);
        let more: Vec<String> = rest.iter().map(|one| if each { one.name.clone() } else { counted(one.count, &one.name) }).collect();
        text.push_str(if each && lead.count > 1 { ", each with " } else { ", with " });
        text.push_str(&more.join(" and "));
    }
    text
}

fn facts_of(node: &Node) -> Facts {
    let mut out = Facts::default();
    for fact in node.facts.iter().filter(|fact| !fact.hidden) {
        if let Value::Number(number) = &fact.value {
            let text = format!("{} = {}", fact.name, said(&fact.value));
            if number.fit.is_some() {
                out.fits.push(text.clone());
            }
            out.sizes.push(text);
        }
        if let Some(why) = &fact.per {
            out.per.push(format!("{} from {}", fact.name, sourced(why)));
        }
    }
    if let Some(why) = &node.per {
        out.per.insert(0, sourced(why));
    }
    out
}

fn sourced(why: &str) -> String {
    why.strip_prefix("per ").unwrap_or(why).trim_matches('"').to_owned()
}

fn lines(items: &[String]) -> Json {
    Json::List(items.iter().map(|item| Json::text(item.clone())).collect())
}

pub(super) fn three(v: V3, sep: &str) -> String {
    [v.x, v.y, v.z].map(mm).join(sep)
}

fn list(text: &mut String, name: &str, items: &[String], most: usize) {
    if !items.is_empty() {
        let shown = items.get(..most.min(items.len())).unwrap_or(items).join(", ");
        let more = items.len().saturating_sub(most);
        let tail = if more > 0 { format!(" and {more} more") } else { String::new() };
        let _written = writeln!(text, "{name}: {shown}{tail}");
    }
}

impl Book<'_> {
    fn spots(&self, path: &str) -> Vec<String> {
        let mine = self.machine.bodies.iter().filter(|body| under(&body.path, path));
        mine.filter_map(|body| body.bounds()).map(|room| format!("({})", three(centre_of(room), ", "))).collect()
    }

    fn how(&self, thing: &Thing<'_>, told: &[Told], names: &Names<'_>) -> (Vec<String>, Vec<String>) {
        let line = |one: &Told, line: &str| match &one.group {
            Some(group) => format!("first of the group `{group}`, which {line}"),
            None => line.to_owned(),
        };
        if told.is_empty() {
            if thing.on.is_empty() {
                let text = "the first thing placed; the rest is built on it";
                return (vec![text.to_owned()], vec![text.to_owned()]);
            }
            let say = |on: &String| format!("stands on {}", names.say(on));
            return (thing.on.iter().map(say).collect(), thing.on.iter().map(|on| format!("stands on {on}")).collect());
        }
        told.iter().map(|one| (line(one, &one.line), line(one, &one.full))).unzip()
    }

    fn where_each(&self, members: &[usize], lead: &Kind, names: &Names<'_>) -> Vec<String> {
        let kind = |at: usize| self.kinds.tally(&[at]).first().map(|one| one.name.clone());
        let same: Vec<&Thing<'_>> = members.iter().filter(|at| kind(**at).as_ref() == Some(&lead.name)).filter_map(|at| self.things.get(*at)).collect();
        let mut out = Vec::new();
        for thing in &same {
            let spots = self.spots(&thing.node.path);
            let told = join::of(self.machine, thing, names);
            let mut line = format!("`{}`", strip_root(&self.machine.design.root, &thing.node.path));
            if spots.len() > 1 {
                line.push_str(&format!(", {} of them", spots.len()));
            }
            line.push_str(&format!(" at {}", spots.get(..SPOTS.min(spots.len())).unwrap_or_default().join(" ")));
            if same.len() > 1 {
                for one in &told {
                    line.push_str(&format!("; {}", one.line));
                    if !one.options.is_empty() {
                        line.push_str(&format!(": {}", one.options.join(", ")));
                    }
                }
            }
            out.push(line);
        }
        out
    }

    pub(super) fn page(&self, sheet: &Sheet<'_>) -> Json {
        let names = Names { things: self.things, names: &self.names };
        let kinds = self.kinds.tally(sheet.members);
        let Some(thing) = sheet.members.first().and_then(|at| self.things.get(*at)) else {
            return Json::Object(Vec::new());
        };
        let node = thing.node;
        let name = sheet.members.first().and_then(|at| self.names.get(*at)).cloned().unwrap_or_default();
        let fallback = Kind { name, material: String::new(), count: 1, first: 0 };
        let lead = kinds.first().unwrap_or(&fallback);
        let title = if kinds.is_empty() { lead.name.clone() } else { title(&kinds) };
        let root = &self.machine.design.root;
        let paths: Vec<String> = sheet.members.iter().filter_map(|at| self.things.get(*at)).map(|one| one.node.path.clone()).collect();
        let more = paths.len().saturating_sub(1);
        let short = strip_root(root, &node.path);
        let short = if short.is_empty() { node.path.as_str() } else { short };
        let small = if more > 0 { format!("{short} and {more} more") } else { short.to_owned() };
        let title = match sheet.change {
            Some(change) => format!("{}: {title}", change.what.word()),
            None => title,
        };
        let mut text = format!("{title}\n");
        if let Some(change) = sheet.change {
            change.lines.iter().for_each(|line| {
                let _written = writeln!(text, "  {line}");
            });
            if change.what == What::Gone {
                text.push_str("What it was:\n");
            }
        }
        let told = join::of(self.machine, thing, &names);
        let (how, full) = self.how(thing, &told, &names);
        let options: Vec<String> = told.iter().flat_map(|one| one.options.iter().cloned()).collect();
        let numbers = told.iter().any(|one| one.numbers);
        let by = if numbers { "numbers typed in the design" } else { "touching" };
        let each = if lead.count > 1 { self.where_each(sheet.members, lead, &names) } else { Vec::new() };
        if each.len() < 2 {
            let _written = writeln!(text, "Joined: {}", how.join("; "));
            if !options.is_empty() {
                let by = if numbers { "by numbers typed in the design" } else { "by touching, no number typed" };
                let _written = writeln!(text, "Placed {by}: {}", options.join(", "));
            }
        }
        if !each.is_empty() {
            let _written = writeln!(text, "Where, as centres (x, y, z) in mm:\n  {}", each.join("\n  "));
        }
        for kind in kinds.iter().skip(1) {
            if let Some(one) = self.things.get(kind.first) {
                let lines: Vec<String> = join::of(self.machine, one, &names).into_iter().map(|told| told.line).collect();
                let _written = writeln!(text, "{}: {}", kind.name, lines.join("; "));
            }
        }
        let room = thing.room.map(|room| (three(centre_of(room), ", "), three(room.size(), " x ")));
        if let Some((centre, size)) = &room {
            if each.is_empty() {
                let _written = writeln!(text, "Where: centre at ({centre}) mm; outside size {size} mm along x, y, z");
            }
        }
        let materials: Vec<String> = kinds.iter().filter(|kind| !kind.material.is_empty()).map(|kind| kind.material.clone()).collect();
        if let Some(own) = materials.first() {
            let mixed = materials.iter().any(|one| one != own);
            let all = kinds.iter().map(|kind| format!("{} ({})", kind.material, kind.name)).collect::<Vec<_>>().join(", ");
            let _written = writeln!(text, "Material: {}", if mixed { &all } else { own });
        }
        let Facts { sizes, fits, per } = facts_of(node);
        list(&mut text, "Sizes", &sizes, SIZES);
        list(&mut text, "Fits", &fits, SIZES);
        list(&mut text, "Taken from a source", &per, SIZES);
        let cuts: Vec<String> = thing
            .cuts
            .iter()
            .map(|cut| cut.path.strip_prefix(&format!("{}.", node.path)).unwrap_or(strip_root(root, &cut.path)).to_owned())
            .collect();
        list(&mut text, &format!("Cuts and holes ({})", cuts.len()), &cuts, CUTS);
        let placed = |one: usize| match sheet.change {
            Some(_) => Some(sheet.at),
            None => self.pages.iter().position(|page| page.contains(&one)),
        };
        let rules = self.rules.say(self.things, sheet.members, &self.names, &placed, sheet.at);
        let wrong = rules.iter().filter(|rule| rule.fails()).count();
        let rules: Vec<String> = rules.iter().map(Said::line).collect();
        let most = RULES.max(wrong).min(rules.len());
        let _written = writeln!(text, "Rules:\n  {}", rules.get(..most).unwrap_or_default().join("\n  "));
        if rules.len() > most {
            let _written = writeln!(text, "  and {} more, all in `facts.rules` of pages.json", rules.len() - most);
        }
        let mut fields = vec![
            ("name", Json::text(lead.name.clone())),
            ("path", Json::text(node.path.clone())),
            ("paths", lines(&paths)),
            ("part", Json::text(node.of.clone())),
            ("count", Json::Number(lead.count)),
            ("joined", lines(&full)),
        ];
        if !options.is_empty() {
            fields.push(("placed", Json::Object(vec![("by", Json::text(by)), ("how", lines(&options))])));
        }
        if !each.is_empty() {
            fields.push(("each", lines(&each)));
        }
        if let Some((centre, size)) = room.filter(|_| each.is_empty()) {
            fields.push(("where", Json::text(format!("centre ({centre}) mm along x, y, z"))));
            fields.push(("box", Json::text(format!("{size} mm along x, y, z"))));
        }
        if let Some(own) = materials.into_iter().next() {
            fields.push(("material", Json::text(own)));
        }
        if kinds.len() > 1 {
            let with = |kind: &Kind| Json::Object(vec![
                ("name", Json::text(kind.name.clone())),
                ("count", Json::Number(kind.count)),
                ("material", Json::text(kind.material.clone())),
            ]);
            fields.push(("with", Json::List(kinds.iter().skip(1).map(with).collect())));
        }
        fields.push(("sizes", lines(&sizes)));
        fields.push(("fits", lines(&fits)));
        fields.push(("per", lines(&per)));
        fields.push(("cuts", lines(&cuts)));
        fields.push(("rules", lines(&rules)));
        if let Some(change) = sheet.change {
            fields.push(("change", Json::text(change.what.word().to_lowercase())));
            fields.push(("changes", lines(&change.lines)));
        }
        sheet.json(title, small, &text, fields)
    }

    pub(super) fn moved(&self, sheet: &Sheet<'_>, lines_of: &[String]) -> Json {
        let first = sheet.members.first().and_then(|at| self.names.get(*at)).cloned().unwrap_or_default();
        let more = sheet.members.len().saturating_sub(1);
        let title = format!("Moved together: {first} and {more} more");
        let things = || sheet.members.iter().filter_map(|at| Some((self.names.get(*at)?, self.things.get(*at)?)));
        let root = &self.machine.design.root;
        let each: Vec<String> = things()
            .map(|(name, thing)| {
                let spots = self.spots(&thing.node.path);
                let shown = spots.get(..SPOTS.min(spots.len())).unwrap_or_default().join(" ");
                format!("{name} (`{}`), now at {shown}", strip_root(root, &thing.node.path))
            })
            .collect();
        let paths: Vec<String> = things().map(|(_, thing)| thing.node.path.clone()).collect();
        let short = paths.first().map(|path| strip_root(root, path)).unwrap_or_default();
        let text = format!("{title}\n  {}\nEach thing, as centres (x, y, z) in mm:\n  {}", lines_of.join("\n  "), each.join("\n  "));
        let fields = vec![
            ("name", Json::text(first)),
            ("paths", lines(&paths)),
            ("each", lines(&each)),
            ("change", Json::text("moved")),
            ("changes", lines(lines_of)),
        ];
        sheet.json(title, format!("{short} and {more} more"), &text, fields)
    }
}
