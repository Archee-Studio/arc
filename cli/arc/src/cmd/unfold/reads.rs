use std::collections::BTreeMap;

use arc_compiler::eval::{EvaluatedPart, Program, Value};
use arc_compiler::syntax::ast::walk::each_member_expr;
use arc_compiler::syntax::{Expr, JoinOption, PartDecl, PartMember, UnaryOp, format_expr};

use super::room::{Chain, DEEP, Given, Paths, Room, either, head, joined, members};
use super::things::{above, under};

const HOUR: f64 = 3600.0;

#[derive(Clone)]
struct Shown {
    text: String,
    value: Option<String>,
    path: Option<String>,
}

struct Why {
    expr: String,
    shown: Vec<Shown>,
}

pub(super) struct Rule {
    pub off: Option<String>,
    pub owner: String,
    pub said: String,
    pub expr: String,
    pub passed: bool,
    pub values: Vec<String>,
    pub reads: Paths,
    pub wide: Paths,
    shown: Vec<Shown>,
}

pub(super) struct Reads<'a> {
    program: &'a Program,
    root: &'a EvaluatedPart,
    pub sizes: BTreeMap<String, Paths>,
    pub rules: Vec<Rule>,
    same: BTreeMap<String, String>,
    whys: BTreeMap<String, Why>,
}

pub(super) fn look<'a>(root: &'a EvaluatedPart, path: &str) -> Option<&'a Value> {
    let mut part = root;
    let mut names = path.strip_prefix(root.path.as_str())?.trim_start_matches('.').split('.').peekable();
    while let Some(name) = names.next() {
        if names.peek().is_none() {
            return part.fields.get(name);
        }
        part = match part.children.get(name) {
            Some(child) => child,
            None => match part.fields.get(name)? {
                Value::PartInstance(child) => child,
                _ => return None,
            },
        };
    }
    None
}

fn hours(text: String) -> String {
    let long = text.strip_suffix(" s").and_then(|size| size.parse::<f64>().ok()).filter(|size| *size >= HOUR);
    long.map_or(text, |size| format!("{:.0} h", size / HOUR))
}

pub(super) fn short(value: &Value) -> Option<String> {
    match value {
        Value::PartInstance(_) => None,
        Value::List(items) => {
            let each: Option<Vec<String>> = items.iter().map(short).collect();
            each.map(|each| format!("[{}]", each.join(", ")))
        }
        other => arc_machine::plain_value(other).map(|plain| hours(super::join::said(&plain))),
    }
}

impl<'a> Reads<'a> {
    pub(super) fn of(root: &'a EvaluatedPart, program: &'a Program, name: &str) -> Self {
        let mut all = Self {
            program,
            root,
            sizes: BTreeMap::new(),
            rules: Vec::new(),
            same: BTreeMap::new(),
            whys: BTreeMap::new(),
        };
        let decl = program.find_part(0, &root.part_name);
        let (home, decl) = decl.map_or((0, None), |(home, decl)| (home, Some(decl)));
        all.visit(&Room { part: root, home, decl: decl.as_ref(), given: BTreeMap::new() });
        all.finish(name);
        all
    }

    fn visit(&mut self, room: &Room<'_>) {
        self.rules_of(room);
        for member in members(room.decl) {
            if let PartMember::Join { targets, options, entries, .. } = member {
                self.options(room, targets, options);
                for entry in entries {
                    self.options(room, std::slice::from_ref(&entry.target), &entry.options);
                }
            }
        }
        for (name, child) in &room.part.children {
            let mut sizes = Paths::new();
            let value = room.value(name);
            if let Some(value) = value {
                sizes = room.reads(value);
            }
            let made = value.and_then(|value| room.call(value, self.program, &child.part_name));
            let inner = match made {
                Some((args, names, home, decl)) => {
                    let mut given = BTreeMap::new();
                    for (at, arg) in args.iter().enumerate() {
                        let own = names.get(at).cloned().flatten();
                        let Some(param) = own.or_else(|| decl.params.get(at).map(|param| param.name.clone())) else {
                            continue;
                        };
                        let reads = room.reads(arg);
                        let same = reads.first().filter(|_| reads.len() == 1 && head(arg).is_some());
                        let bound = same.map_or_else(|| Given::From(reads.clone()), |path| Given::Same(path.clone()));
                        if let Given::Same(path) = &bound {
                            self.same.insert(format!("{}.{param}", child.path), path.clone());
                        }
                        given.insert(param, bound);
                    }
                    Some((home, decl, given))
                }
                None => self.anywhere(&child.part_name).map(|(home, decl)| (home, decl, BTreeMap::new())),
            };
            if let Some((home, decl, given)) = &inner {
                let inside = Room { part: child, home: *home, decl: Some(decl), given: given.clone() };
                for member in members(Some(decl)) {
                    if !matches!(member, PartMember::Require { .. }) {
                        each_member_expr(member, &mut |expr| inside.gather(expr, DEEP, &mut sizes));
                    }
                }
                self.visit(&inside);
            } else {
                self.visit(&Room { part: child, home: 0, decl: None, given: BTreeMap::new() });
            }
            sizes.retain(|path| !under(path, &child.path));
            self.sizes.entry(child.path.clone()).or_default().extend(sizes);
        }
    }

    fn anywhere(&self, name: &str) -> Option<(usize, PartDecl)> {
        let mut homes = self.program.modules.iter().enumerate();
        homes.find_map(|(home, module)| module.parts.get(name).map(|decl| (home, decl.clone())))
    }

    fn options(&mut self, room: &Room<'_>, targets: &[Expr], options: &[JoinOption]) {
        for (first, _) in targets.iter().filter_map(head) {
            let own = self.sizes.entry(format!("{}.{first}", room.part.path)).or_default();
            for option in options {
                own.extend(room.reads(&option.value));
            }
        }
    }

    fn value<'r>(&self, room: &'r Room<'_>, chain: &Chain) -> Option<&'r Value>
    where
        'a: 'r,
    {
        let far = || chain.exact.as_ref().and_then(|path| look(self.root, path));
        look(room.part, &chain.own).or_else(far)
    }

    fn told(&self, room: &Room<'_>, chains: &[Chain]) -> Vec<Shown> {
        let one = |chain: &Chain| {
            let value = self.value(room, chain);
            Shown {
                text: chain.text.clone(),
                value: value.and_then(short),
                path: matches!(value, Some(Value::Bool(_))).then(|| chain.exact.clone().unwrap_or_else(|| chain.own.clone())),
            }
        };
        chains.iter().map(one).collect()
    }

    fn passed_over(&self, room: &Room<'_>, expr: &Expr) -> Option<String> {
        let mut all = Vec::new();
        either(expr, &mut all);
        let flag = |expr: &Expr| {
            let mut chains = Vec::new();
            room.chains(expr, &mut chains);
            match chains.first().and_then(|chain| self.value(room, chain)) {
                Some(Value::Bool(flag)) => Some(*flag),
                _ => None,
            }
        };
        let (last, before) = all.split_last()?;
        if head(last).is_some() && flag(last) == Some(true) {
            return None;
        }
        let by: Vec<String> = before
            .iter()
            .filter_map(|one| match one {
                Expr::Unary { op: UnaryOp::Not, expr, .. } if head(expr).is_some() && flag(expr) == Some(false) => {
                    Some(format!("{} = false", format_expr(expr)))
                }
                one if head(one).is_some() && flag(one) == Some(true) => Some(format!("{} = true", format_expr(one))),
                _ => None,
            })
            .collect();
        (!by.is_empty()).then(|| by.join(" and "))
    }

    fn rules_of(&mut self, room: &Room<'_>) {
        for member in members(room.decl) {
            if let PartMember::Assign { name, value, .. } = member {
                let path = format!("{}.{name}", room.part.path);
                if let Some((first, rest)) = head(value) {
                    let to = room.exact(first, &rest, DEEP).unwrap_or_else(|| joined(&format!("{}.{first}", room.part.path), &rest));
                    self.same.insert(path, to);
                } else if matches!(room.part.fields.get(name), Some(Value::Bool(_))) {
                    let mut chains = Vec::new();
                    room.chains(value, &mut chains);
                    let why = Why { expr: format_expr(value), shown: self.told(room, &chains) };
                    self.whys.insert(path, why);
                }
            }
        }
        for known in &room.part.invariants {
            let expr = members(room.decl).into_iter().find_map(|member| match member {
                PartMember::Require { expr, span, .. } if span.start == known.start => Some(expr),
                _ => None,
            });
            let mut chains = Vec::new();
            let mut wide = Paths::new();
            if let Some(expr) = expr {
                room.chains(expr, &mut chains);
                room.wide(expr, DEEP, &mut wide);
            }
            let reads: Paths = chains.iter().flat_map(|chain| chain.paths.iter().cloned()).collect();
            wide.extend(reads.iter().cloned());
            self.rules.push(Rule {
                off: expr.filter(|_| known.passed).and_then(|expr| self.passed_over(room, expr)),
                owner: room.part.path.clone(),
                said: known.message.clone().unwrap_or_default(),
                expr: expr.map(format_expr).unwrap_or_default(),
                passed: known.passed,
                shown: self.told(room, &chains),
                values: Vec::new(),
                reads,
                wide,
            });
        }
    }

    fn origin(&self, path: &str) -> String {
        let mut path = path.to_owned();
        for _ in 0..DEEP {
            let whole = std::iter::once(path.as_str()).chain(above(&path));
            let Some((from, to)) = whole.filter_map(|part| self.same.get_key_value(part)).next() else {
                break;
            };
            let next = path.strip_prefix(from.as_str()).map(|rest| format!("{to}{rest}"));
            match next.filter(|next| *next != path) {
                Some(next) => path = next,
                None => break,
            }
        }
        path
    }

    fn values(&self, shown: &[Shown]) -> Vec<String> {
        let said = |shown: &[Shown]| -> Vec<String> {
            shown.iter().filter_map(|one| Some(format!("{} = {}", one.text, one.value.as_ref()?))).collect()
        };
        let mut out = vec![said(shown).join(", ")];
        let mut next: Vec<Shown> = shown.to_vec();
        for _ in 0..DEEP {
            let Some(one) = next.pop() else {
                break;
            };
            let Some(why) = one.path.and_then(|path| self.whys.get(&self.origin(&path))) else {
                continue;
            };
            let values = said(&why.shown).join(", ");
            let line = format!("{} is {}", one.text, why.expr);
            out.push(if values.is_empty() { line } else { format!("{line}, {values}") });
            next.extend(why.shown.iter().cloned());
        }
        out.retain(|line| !line.is_empty());
        out
    }

    fn finish(&mut self, name: &str) {
        let own = self.root.path.clone();
        let out = |path: &str| match self.origin(path).strip_prefix(own.as_str()) {
            Some(rest) => format!("{name}{rest}"),
            None => path.to_owned(),
        };
        let all = |paths: &Paths| paths.iter().map(|path| out(path)).collect::<Paths>();
        let here = |path: &str| path.strip_prefix(own.as_str()).map_or_else(|| path.to_owned(), |rest| format!("{name}{rest}"));
        let rules: Vec<(Vec<String>, String, Paths, Paths)> = self
            .rules
            .iter()
            .map(|rule| {
                let mut wide = all(&rule.wide);
                for path in &rule.wide {
                    let inside = above(path).filter(|up| *up != rule.owner && under(up, &rule.owner));
                    for sizes in inside.filter_map(|up| self.sizes.get(up)) {
                        wide.extend(all(sizes));
                    }
                }
                (self.values(&rule.shown), here(&rule.owner), all(&rule.reads), wide)
            })
            .collect();
        let sizes = self.sizes.iter().map(|(path, sizes)| (here(path), all(sizes))).collect();
        for (rule, (values, owner, reads, wide)) in self.rules.iter_mut().zip(rules) {
            rule.values = values;
            rule.owner = owner;
            rule.reads = reads;
            rule.wide = wide;
        }
        self.sizes = sizes;
    }
}
