mod body;
mod frame;
mod node;
mod run;
mod shift;
#[cfg(test)]
#[path = "model/store.test.rs"]
mod store;
mod survey;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use arc_solid::{FeatureKind, Pose, Shape, Trim};
use arc_syntax::store::plain;
use arc_syntax::{Expr, Field, Member, Origin, Report};
use serde::{Deserialize, Serialize};

use crate::check::explain;
use crate::eval::{Engine, Found, Halt, ROLE, STUFF};
use crate::ground::{Ground, tested};
use crate::lever::{Spot, Study, Tried, gap, literal, margin};
use crate::library::Of;
use crate::memo::{
    CachedPart, Key, PartMemo, capture_reads, part_key, part_origin, refresh_facts, restore,
};
use crate::place::{Placed, Placer};
use crate::value::Value;

pub use body::bodies;
pub use frame::WorldFrame;
pub use run::{attempt, attempt_with_memo, design, design_with_memo};
pub use shift::{Even, Shift};
pub use survey::{Seen, Survey, survey, survey_with_memo};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub name: String,
    pub value: Value,
    pub formula: String,
    pub input: bool,
    pub hidden: bool,
    pub file: String,
    pub line: usize,
    #[serde(default, skip_serializing_if = "plain")]
    pub spot: Option<Spot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rests: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub shape: Shape,
    pub pose: Pose,
    pub cut: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trims: Vec<Trim>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Round {
    pub size: f64,
    pub pieces: Vec<Piece>,
    #[serde(default, skip_serializing_if = "FeatureKind::is_plain")]
    pub kind: FeatureKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seat {
    pub hosts: Vec<String>,
    pub lifted: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rim {
    #[default]
    Whole,
    Open,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    pub path: String,
    pub of: String,
    pub solid: bool,
    pub cut: bool,
    pub facts: Vec<Fact>,
    pub poses: Vec<Pose>,
    pub pieces: Vec<Piece>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub piece_kinds: Vec<FeatureKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub piece_edge_kinds: Vec<Vec<FeatureKind>>,
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "plain")]
    pub seat: Seat,
    #[serde(default, skip_serializing_if = "plain")]
    pub sunk: Option<Pose>,
    #[serde(default, skip_serializing_if = "plain")]
    pub loose: bool,
    #[serde(default, skip_serializing_if = "plain")]
    pub rim: Rim,
    pub shifts: Vec<Shift>,
    #[serde(default, skip_serializing_if = "plain")]
    pub evens: Vec<Even>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rounds: Vec<Round>,
    #[serde(default, skip_serializing_if = "plain")]
    pub rests: Vec<String>,
    #[serde(default, skip_serializing_if = "plain")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "plain")]
    pub frame: Option<WorldFrame>,
    pub nodes: Vec<Self>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub test: String,
    pub detail: String,
    pub say: Option<String>,
    pub pass: bool,
    pub file: String,
    pub line: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rests: Vec<String>,
    #[serde(default, skip_serializing_if = "plain")]
    pub tried: Option<Box<Tried>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub arc: String,
    pub file: String,
    pub root: Node,
    pub checks: Vec<Check>,
    pub overlaps: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub origins: Vec<Ground>,
    #[serde(default, skip_serializing_if = "plain")]
    pub bases: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "plain")]
    pub meets: Vec<Vec<String>>,
    #[serde(default, skip_serializing_if = "plain")]
    pub study: Option<Box<Study>>,
    #[serde(default, skip_serializing_if = "plain")]
    pub unread: Vec<String>,
    #[serde(default, skip_serializing_if = "plain")]
    pub inferences: Vec<crate::infer::Inference>,
}

struct Builder<'e, 'a> {
    placer: Placer<'e, 'a>,
    checks: Vec<Check>,
    overlaps: Vec<(String, String)>,
    bases: Vec<(String, String)>,
    meets: Vec<Vec<String>>,
    def_hashes: RefCell<BTreeMap<(usize, usize), Key>>,
}

impl<'e, 'a> Builder<'e, 'a> {
    fn new(engine: &'e Engine<'a>, cache: Option<&'e RefCell<PartMemo>>) -> Self {
        Self {
            placer: Placer::new(engine, cache),
            checks: Vec::new(),
            overlaps: Vec::new(),
            bases: Vec::new(),
            meets: Vec::new(),
            def_hashes: RefCell::default(),
        }
    }

    fn root(&mut self, id: usize) -> Result<Node, Vec<Report>> {
        let built = self.node(id);
        let mut reports = self.placer.engine.take();
        match built {
            Ok(root) if reports.is_empty() => Ok(root),
            _ => {
                reports.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
                Err(reports)
            }
        }
    }

    fn finish(self, file: String, mut root: Node) -> Design {
        frame::resolve(&mut root, &Pose::default());
        let mut design = Design {
            arc: arc_syntax::VERSION.to_owned(),
            file,
            root,
            checks: self.checks,
            overlaps: self.overlaps,
            origins: Vec::new(),
            bases: self.bases,
            meets: self.meets,
            study: None,
            unread: Vec::new(),
            inferences: Vec::new(),
        };
        let engine = self.placer.engine;
        engine.ground(&mut design);
        engine.idle(&mut design);
        design.inferences = crate::infer::infer_design(&mut design);
        if engine.ask.study {
            let study = Study::new(&design, &engine.reads.users.borrow());
            design.study = Some(Box::new(study));
        }
        design
    }

    fn words(&self, file: usize, expr: &Expr) -> String {
        let source = self.placer.engine.source(file);
        source
            .text
            .get(expr.span.start..expr.span.end)
            .unwrap_or("")
            .to_owned()
    }

    fn fact(&self, id: usize, file: usize, field: &Field, shown: (bool, bool)) -> Found<Fact> {
        let value = self.placer.engine.get(id, &field.name, file)?;
        let source = self.placer.engine.source(file);
        Ok(Fact {
            name: field.name.text.clone(),
            value,
            formula: self.words(file, &field.value),
            input: shown.0,
            hidden: shown.1,
            file: source.name.clone(),
            line: self.placer.engine.source_line(file, field.name.span.start),
            spot: (literal(&field.value) && !self.placer.engine.library(file)).then_some(Spot {
                file,
                start: field.value.span.start,
            }),
            origin: field.origin.clone(),
            rests: Vec::new(),
        })
    }

    fn facts(&self, id: usize) -> Found<Vec<Fact>> {
        let engine = self.placer.engine;
        let scope = engine.scope(id)?;
        let home = scope.home_file(engine);
        let members = engine.active_members(id, &scope)?;
        let count = members.iter().filter_map(|m| m.name()).count();
        let mut facts: Vec<Found<Fact>> = Vec::with_capacity(count);
        for member in members {
            facts.push(match member {
                Member::In(input) => match (scope.given(&input.name.text), &input.value) {
                    (Some(field), _) => self.fact(id, home, field, (true, false)),
                    (None, Some(default)) => {
                        let field = Field {
                            name: input.name.clone(),
                            value: default.clone(),
                            origin: input.origin.clone(),
                        };
                        self.fact(id, scope.file, &field, (true, false))
                    }
                    (None, None) => engine.extra_input_fact(id, &scope, input),
                },
                Member::Let(field) => {
                    if matches!(
                        field.value.kind,
                        arc_syntax::ExprKind::None | arc_syntax::ExprKind::Range { .. }
                    ) {
                        continue;
                    }
                    self.fact(id, scope.file, field, (false, true))
                }
                Member::Seal(field) => {
                    let mut fact = self.fact(id, scope.file, field, (false, false));
                    if let Ok(done) = &mut fact {
                        done.spot = None;
                    }
                    fact
                }
                Member::Set(field) => match scope.told(&field.name.text) {
                    Some(given) => self.fact(id, home, given, (true, false)),
                    None => self.fact(id, scope.file, field, (false, false)),
                },
                Member::Join(_) | Member::Check { .. } | Member::When { .. } => continue,
            });
        }
        if let Of::Solid(kind) = scope.of {
            for slot in kind.slots {
                if let Some(field) = scope.given(slot.name) {
                    facts.push(self.fact(id, home, field, (true, false)));
                }
            }
        }
        for extra in [STUFF, ROLE] {
            let named = |member: &Member| member.name().is_some_and(|name| name.text == extra);
            if engine.members(&scope).iter().any(named) {
                continue;
            }
            if let Some(field) = scope.told(extra) {
                facts.push(self.fact(id, home, field, (true, false)));
            } else if let Some(value) = scope.extra.get(extra) {
                let source = engine.source(home);
                facts.push(Ok(Fact {
                    name: extra.to_owned(),
                    value: value.clone(),
                    formula: extra.to_owned(),
                    input: true,
                    hidden: false,
                    file: source.name.clone(),
                    line: engine.source_line(home, scope.span.start),
                    spot: None,
                    origin: None,
                    rests: Vec::new(),
                }));
            }
        }
        for &name in engine.ask.hints {
            let own =
                |member: &Member| matches!(member, Member::In(input) if input.name.text == name);
            if let Some(field) = scope.given(name)
                && !engine.members(&scope).iter().any(own)
            {
                facts.push(self.fact(id, home, field, (true, false)));
            }
        }
        let broken = facts.iter().any(Result::is_err);
        if broken {
            return Err(Halt);
        }
        facts.into_iter().collect()
    }

    fn test(
        &mut self,
        id: usize,
        label: Option<&arc_syntax::Name>,
        test: &'a Expr,
        say: Option<&String>,
    ) -> Found<()> {
        let engine = self.placer.engine;
        let scope = engine.scope(id)?;
        let source = engine.source(scope.file);
        let value = engine.within(tested(&scope.path, self.checks.len()), || {
            self.placer.seats(id, test)?;
            engine.eval(id, scope.file, test)
        })?;
        let Some(pass) = value.flag() else {
            return engine.fail(
                scope.file,
                test.span,
                format!("a check needs true or false, got {}", value.what()),
                "write a test such as d > 10 mm",
            );
        };
        let eval = |expr: &Expr| engine.eval(id, scope.file, expr).ok();
        let ask = engine.ask;
        let tried = (ask.study || !ask.swaps.is_empty()).then(|| {
            Box::new(Tried {
                step: tested(&scope.path, self.checks.len()),
                margin: margin(test, &eval),
                gap: (ask.study && !pass).then(|| gap(test, &eval)).flatten(),
                lines: ask
                    .study
                    .then(|| engine.lines(id, scope.file, test))
                    .flatten(),
            })
        });
        self.checks.push(Check {
            path: scope.path.clone(),
            label: label.map(|n| n.text.clone()),
            test: self.words(scope.file, test),
            detail: explain(&source, test, &eval),
            say: say.cloned(),
            pass,
            file: source.name.clone(),
            line: engine.source_line(scope.file, test.span.start),
            rests: Vec::new(),
            tried,
        });
        Ok(())
    }

    fn tests(&mut self, id: usize) -> Found<()> {
        let engine = self.placer.engine;
        let scope = engine.scope(id)?;
        for member in engine.active_members(id, &scope)? {
            if let Member::Check { label, test, say } = member {
                self.test(id, label.as_ref(), test, say.as_ref())?;
            }
        }
        Ok(())
    }

    fn shape(&self, id: usize) -> Found<body::BuiltShape> {
        let mode = if self.placer.cuts(id)?.unwrap_or(false) {
            body::Mode::Cut
        } else {
            body::Mode::Solid
        };
        let built = body::from_raws(mode, self.placer.raws(id)?);
        Ok((built, self.placer.place(id)?))
    }

    fn node(&mut self, id: usize) -> Found<Node> {
        let engine = self.placer.engine;
        let scope = engine.scope(id)?;
        let eligible = self.placer.cache.is_some_and(|c| c.borrow().enabled())
            && matches!(scope.of, Of::Part(..))
            && !self.placer.has_refill_under(id);
        let retain =
            scope.home.is_some() || self.placer.cache.is_some_and(|c| c.borrow().keeps_root());
        if eligible && retain {
            engine.reads.enable_log();
        }
        let reads_mark = engine.reads.mark();
        let key = eligible
            .then(|| part_key(engine, id, &self.def_hashes))
            .flatten()
            .filter(|_| retain);
        let (part_file, part_offset, part_line) = part_origin(engine, &scope);
        if let Some((key, cache)) = key.zip(self.placer.cache)
            && let Some(cached) = cache.borrow_mut().get_part(key)
        {
            let check_base = self.checks.len();
            let mut restored = restore(
                &cached,
                &scope.path,
                &scope.name,
                check_base,
                (part_line, part_offset),
            );
            let home = scope.home_file(engine);
            let overlay = |name: &str| -> Found<Option<Fact>> {
                let is_in = engine
                    .members(&scope)
                    .iter()
                    .any(|m| matches!(m, Member::In(i) if i.name.text == name));
                let field = scope
                    .given(name)
                    .filter(|_| is_in || engine.is_hint(name) || scope.told(name).is_some());
                match field {
                    Some(field) => self.fact(id, home, field, (true, false)).map(Some),
                    None => Ok(None),
                }
            };
            refresh_facts(engine, id, &mut restored.node.facts, &overlay)?;
            self.checks.extend(restored.checks);
            self.overlaps.extend(restored.overlaps);
            self.bases.extend(restored.bases);
            self.meets.extend(restored.meets);
            for (k, u) in restored.reads {
                engine.reads.record(k, &u);
            }
            return Ok(restored.node);
        }
        let checks_start = self.checks.len();
        let overlaps_start = self.overlaps.len();
        let bases_start = self.bases.len();
        let meets_start = self.meets.len();
        let node = self.build_node(id)?;
        if let Some((key, cache)) = key.zip(self.placer.cache) {
            let entry = CachedPart {
                prefix: scope.path.clone(),
                file_name: engine.source(part_file).name.clone(),
                file_id: part_file,
                base_line: part_line,
                base_offset: part_offset,
                node: node.clone(),
                checks: self.checks.get(checks_start..).unwrap_or(&[]).to_vec(),
                overlaps: self.overlaps.get(overlaps_start..).unwrap_or(&[]).to_vec(),
                bases: self.bases.get(bases_start..).unwrap_or(&[]).to_vec(),
                meets: self.meets.get(meets_start..).unwrap_or(&[]).to_vec(),
                reads: capture_reads(engine, reads_mark, &scope.path),
                check_base: checks_start,
            };
            cache.borrow_mut().put_part(key, entry);
        }
        Ok(node)
    }

    fn build_node(&mut self, id: usize) -> Found<Node> {
        let engine = self.placer.engine;
        let scope = engine.scope(id)?;
        let facts = self.facts(id)?;
        engine.check_part_specs(id)?;
        self.tests(id)?;
        let solid = matches!(scope.of, Of::Solid(_));
        let ((cut, pieces, piece_kinds, piece_edge_kinds), placed) = if engine.ask.light {
            ((false, Vec::new(), Vec::new(), Vec::new()), Rc::default())
        } else {
            self.shape(id)?
        };
        self.overlaps.extend(placed.overlaps.iter().cloned());
        self.bases.extend(placed.bases.iter().cloned());
        self.meets.extend(placed.meets.iter().cloned());
        let mut nodes = Vec::new();
        let mut broken = false;
        for fact in &facts {
            let Value::Thing { id: child, .. } = fact.value else {
                continue;
            };
            if let Of::Part(file_idx, part_idx) = scope.of
                && engine
                    .library
                    .part((file_idx, part_idx))
                    .is_some_and(|p| p.exports.iter().any(|(a, _)| a.text == fact.name))
            {
                continue;
            }
            if engine.scope(child)?.home != Some(id) || placed.gone.contains(&fact.name) {
                continue;
            }
            let Ok(mut node) = self.node(child) else {
                broken = true;
                continue;
            };
            let found = placed.child(&node.name);
            if let Some(found) = found {
                node.poses.clone_from(&found.poses);
                node.host.clone_from(&found.host);
                node.seat.clone_from(&found.seat);
                node.sunk = found.sunk;
                node.loose = found.loose;
                node.rim = found.rim;
                node.shifts.clone_from(&found.shifts);
                node.evens.clone_from(&found.evens);
                node.rounds.clone_from(&found.rounds);
            }
            nodes.push(node);
        }
        if broken {
            return Err(Halt);
        }
        let role = facts
            .iter()
            .find(|fact| fact.name == ROLE)
            .and_then(|fact| fact.value.text())
            .filter(|text| !text.is_empty())
            .map(str::to_owned);
        Ok(Node {
            name: scope.name.clone(),
            path: scope.path.clone(),
            of: match scope.of {
                Of::Solid(kind) => kind.name.to_owned(),
                Of::Part(file, part) => engine
                    .library
                    .part((file, part))
                    .map_or_else(String::new, |part| part.name.text.clone()),
            },
            solid,
            cut,
            facts,
            poses: vec![Pose::default()],
            pieces,
            piece_kinds,
            piece_edge_kinds,
            host: None,
            seat: Seat::default(),
            sunk: None,
            loose: false,
            rim: Rim::Whole,
            shifts: Vec::new(),
            evens: Vec::new(),
            rounds: Vec::new(),
            rests: Vec::new(),
            role,
            frame: None,
            nodes,
        })
    }
}
