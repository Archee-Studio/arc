mod blame;
mod consts;
mod expr;
mod extra;
mod flow;
mod guard;
mod names;
mod refine;
mod sugar;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

pub use expr::evaluate;
pub(crate) use names::{FastMap, FastSet, Interner, ReportSet, Symbol};
pub(crate) use sugar::Outcome;
pub(crate) use sugar::format_tol_fit;
pub use sugar::parse_tol_fit;

use arc_syntax::{ExprKind, Field, Member, Name, Report, Source, Span, kind as dims_of, nearest};

use crate::ground::Reads;
use crate::library::{Library, Of};
use crate::slope::Line;
use crate::value::{Quantity, Value, Wrong, alike};

#[derive(Debug)]
pub struct Halt;

pub type Names<'a> = &'a dyn Fn(&str) -> Option<Value>;

#[derive(Clone)]
pub(super) enum State {
    Busy,
    Done(Value),
    Absent,
    Range {
        start: Option<Quantity>,
        end: Option<Quantity>,
        inclusive: bool,
    },
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gap {
    Told,
    Quiet,
}

pub(crate) struct Scope<'a> {
    pub(crate) of: Of,
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) file: usize,
    pub(crate) home: Option<usize>,
    pub(crate) given: &'a [Field],
    pub(crate) extra: FastMap<String, Value>,
    pub(crate) spread_fields: FastMap<String, &'a Field>,
    pub(crate) span: Span,
    pub(crate) gap: Gap,
    pub(crate) state: RefCell<FastMap<Symbol, State>>,
    pub(crate) when_cache: RefCell<FastMap<usize, bool>>,
    pub(crate) when_busy: RefCell<FastSet<usize>>,
}

pub(crate) struct Engine<'a> {
    pub(crate) library: &'a Library,
    breaks: RefCell<FastMap<usize, Vec<usize>>>,
    pub(crate) symbols: RefCell<Interner>,
    names: names::Index<'a>,
    scopes: RefCell<Vec<Rc<Scope<'a>>>>,
    reports: RefCell<ReportSet>,
    pub(crate) trail: RefCell<Vec<String>>,
    pub(crate) reads: Reads,
    seats: RefCell<FastMap<(usize, usize), Value>>,
    consts: RefCell<FastMap<(usize, usize), consts::ConstState>>,
    pub(crate) ask: &'a Ask,
    overrides: FastMap<crate::lever::Spot, f64>,
    pub(crate) slopes: RefCell<FastMap<(usize, String), Option<Line>>>,
    pub(crate) solving: RefCell<FastSet<(usize, String)>>,
    pub(crate) quiet_absent: Cell<bool>,
    depth: Cell<usize>,
}

use crate::lever::Ask;

pub(crate) type Found<T> = Result<T, Halt>;

pub const HINTS: [&str; 7] = ["cad", "cae", "cam", "cfd", "dfm", "dossier", "mesh"];

pub(crate) const STUFF: &str = "material";
pub(crate) const ROLE: &str = "role";

impl<'a> Engine<'a> {
    pub(crate) fn new(library: &'a Library, ask: &'a Ask) -> Self {
        Self {
            library,
            breaks: RefCell::default(),
            symbols: RefCell::default(),
            names: names::Index::default(),
            scopes: RefCell::new(Vec::new()),
            reports: RefCell::default(),
            trail: RefCell::new(Vec::new()),
            reads: Reads::default(),
            seats: RefCell::default(),
            consts: RefCell::default(),
            ask,
            overrides: guard::overrides(&ask.swaps),
            slopes: RefCell::default(),
            solving: RefCell::default(),
            quiet_absent: Cell::new(false),
            depth: Cell::new(0),
        }
    }

    pub(crate) fn seat(&self, id: usize, span: Span, value: Value) {
        self.seats.borrow_mut().insert((id, span.start), value);
    }

    pub(crate) fn take(&self) -> Vec<Report> {
        self.reports.borrow_mut().take()
    }

    pub(crate) fn source(&self, file: usize) -> Arc<Source> {
        self.library
            .files
            .get(file)
            .map_or_else(|| Source::new("", ""), |loaded| Arc::clone(&loaded.source))
    }

    pub(crate) fn fail<T>(
        &self,
        file: usize,
        span: Span,
        message: impl Into<String>,
        fix: impl Into<String>,
    ) -> Found<T> {
        let report = Report::new(&self.source(file), span, message, fix);
        self.reports.borrow_mut().push(report);
        Err(Halt)
    }

    pub(crate) fn push_report<T>(&self, report: Report) -> Found<T> {
        self.reports.borrow_mut().push(report);
        Err(Halt)
    }

    pub(crate) fn check<T>(&self, file: usize, span: Span, result: Result<T, Wrong>) -> Found<T> {
        result.or_else(|wrong| self.fail(file, span, wrong.message, wrong.fix))
    }

    pub(crate) fn scope(&self, id: usize) -> Found<Rc<Scope<'a>>> {
        self.scopes.borrow().get(id).cloned().ok_or(Halt)
    }

    pub(crate) fn open(&self, scope: Scope<'a>) -> usize {
        let mut scopes = self.scopes.borrow_mut();
        scopes.push(Rc::new(scope));
        scopes.len() - 1
    }

    pub(crate) fn root(&self, target: (usize, usize), gap: Gap) -> Option<usize> {
        let part = self.library.part(target)?;
        Some(self.open(Scope {
            of: Of::Part(target.0, target.1),
            name: part.name.text.clone(),
            path: part.name.text.clone(),
            file: target.0,
            home: None,
            given: &[],
            extra: FastMap::default(),
            spread_fields: FastMap::default(),
            span: part.name.span,
            gap,
            state: RefCell::default(),
            when_cache: RefCell::default(),
            when_busy: RefCell::default(),
        }))
    }

    pub(crate) fn members(&self, scope: &Scope<'a>) -> &'a [Member] {
        match scope.of {
            Of::Part(file, part) => self
                .library
                .part((file, part))
                .map_or(&[], |part| part.members.as_slice()),
            Of::Solid(_) => &[],
        }
    }

    pub(crate) fn lost(&self, scope: &Scope<'a>, name: &str) -> bool {
        match scope.of {
            Of::Part(file, part) => self
                .library
                .part((file, part))
                .is_some_and(|part| part.lost(name)),
            Of::Solid(_) => false,
        }
    }

    pub(crate) fn inside(&self) -> Vec<Rc<Scope<'a>>> {
        self.scopes.borrow().clone()
    }

    pub(crate) fn get(&self, id: usize, name: &Name, from: usize) -> Found<Value> {
        let out = self.get_outcome(id, name, from)?;
        out.into_value(name.span).map_err(|(span, wrong)| {
            self.fail::<()>(from, span, wrong.message, wrong.fix)
                .err()
                .unwrap_or(Halt)
        })
    }

    pub(super) fn get_outcome(&self, id: usize, name: &Name, from: usize) -> Found<Outcome> {
        let scope = self.scope(id)?;
        self.read(|| format!("{}.{}", scope.path, name.text));
        self.peek_outcome(id, name, from)
    }

    pub(crate) fn peek(&self, id: usize, name: &Name, from: usize) -> Found<Value> {
        let out = self.peek_outcome(id, name, from)?;
        out.into_value(name.span).map_err(|(span, wrong)| {
            self.fail::<()>(from, span, wrong.message, wrong.fix)
                .err()
                .unwrap_or(Halt)
        })
    }

    pub(super) fn peek_outcome(&self, id: usize, name: &Name, from: usize) -> Found<Outcome> {
        let scope = self.scope(id)?;
        let text = name.text.as_str();
        let sym = self.intern(text);
        let state = scope.state.borrow().get(&sym).cloned();
        match state {
            Some(State::Done(value)) => return Ok(Outcome::Val(value)),
            Some(State::Absent) => return Ok(Outcome::Absent),
            Some(State::Range {
                start,
                end,
                inclusive,
            }) => {
                return Ok(Outcome::Range {
                    start,
                    end,
                    inclusive,
                });
            }
            Some(State::Failed) => return Err(Halt),
            Some(State::Busy) => {
                let trail = self.trail.borrow();
                let full = format!("{}.{text}", scope.path);
                let start = trail.iter().position(|step| *step == full).unwrap_or(0);
                let mut steps: Vec<&str> = trail
                    .get(start..)
                    .unwrap_or_default()
                    .iter()
                    .map(String::as_str)
                    .filter(|step| !step.is_empty())
                    .collect();
                steps.push(&full);
                let chain: Vec<String> = steps.into_iter().map(str::to_owned).collect();
                let report = Report::new(
                    &self.source(from),
                    name.span,
                    format!("this goes round in a circle: {}", chain.join(" -> ")),
                    "give one of them its own value",
                )
                .with_code("E0304")
                .with_chain(chain);
                return self.push_report(report);
            }
            None => {}
        }
        scope.state.borrow_mut().insert(sym, State::Busy);
        let step = format!("{}.{text}", scope.path);
        let result = self.deeper(guard::LINK, (from, name.span), || {
            self.within(step, || self.work_out(id, &scope, name, from))
        });
        let state = match &result {
            Ok(Outcome::Val(value)) => State::Done(value.clone()),
            Ok(Outcome::Absent) => State::Absent,
            Ok(Outcome::Range {
                start,
                end,
                inclusive,
            }) => State::Range {
                start: start.clone(),
                end: end.clone(),
                inclusive: *inclusive,
            },
            Err(_) => State::Failed,
        };
        let mut map = scope.state.borrow_mut();
        if let Some(slot) = map.get_mut(&sym) {
            *slot = state;
        } else {
            map.insert(sym, state);
        }
        result
    }

    fn work_out(&self, id: usize, scope: &Scope<'a>, name: &Name, from: usize) -> Found<Outcome> {
        let text = name.text.as_str();
        if let Of::Solid(kind) = scope.of {
            let slot = kind.slots.iter().find(|slot| slot.name == text);
            if let Some(field) = scope.given(text) {
                let value = self.outer(scope, field)?;
                if let Some(slot) = slot {
                    self.suits(slot.kind, &value, scope.home_file(self), field)?;
                } else if text == ROLE {
                    self.suits("text", &value, scope.home_file(self), field)?;
                }
                return Ok(Outcome::Val(value));
            }
            if let Some(extra) = scope.extra.get(text) {
                return Ok(Outcome::Val(extra.clone()));
            }
            if let Some(inherited) = self.inherited_default(scope, text)? {
                return Ok(Outcome::Val(inherited));
            }
            if let Some(slot) = slot {
                if slot.need {
                    return self.fail(
                        scope.home_file(self),
                        scope.span,
                        format!("this {} has no `{text}`", kind.name),
                        format!("add {text} = ... ({})", slot.note),
                    );
                }
                return Ok(Outcome::Val(if slot.kind == "flag" {
                    Value::Flag(false)
                } else {
                    Value::Number(crate::value::Quantity::length(0.0))
                }));
            }
            return self.unknown(scope, name, from).map(Outcome::Val);
        }
        let found_member = match self.member(scope, text) {
            Some(m) => Some(m),
            None => self.when_member(id, scope, text)?,
        };
        if let Some(member) = found_member {
            match member {
                Member::In(input) => {
                    return self.input(id, scope, input);
                }
                Member::Let(field) => {
                    return self.eval_let_member(id, scope, field);
                }
                Member::Seal(field) => {
                    return self.eval_seal_member(id, scope, field);
                }
                Member::Set(field) => {
                    if let Some(given) = scope.told(text) {
                        return self.stuff(scope, given).map(Outcome::Val);
                    }
                    if let ExprKind::HolePick { domain } = &field.value.kind {
                        return self
                            .solve_hole(id, scope, &field.name, domain)
                            .map(Outcome::Val);
                    }
                    return self.set_outcome(id, scope, field);
                }
                _ => {}
            }
        }
        if self.is_hint(text) {
            if let Some(field) = scope.given(text) {
                return self.outer(scope, field).map(Outcome::Val);
            }
            if let Some(extra) = scope.extra.get(text) {
                return Ok(Outcome::Val(extra.clone()));
            }
        }
        if let Some(given) = scope.told(text) {
            return self.stuff(scope, given).map(Outcome::Val);
        }
        if let Some(inherited) = self.inherited_default(scope, text)? {
            return Ok(Outcome::Val(inherited));
        }
        self.unknown(scope, name, from).map(Outcome::Val)
    }

    fn inherited_default(&self, scope: &Scope<'a>, key: &str) -> Found<Option<Value>> {
        let mut cur = scope.home;
        while let Some(parent_id) = cur {
            let parent = self.scope(parent_id)?;
            if let Of::Part(file, part_idx) = parent.of
                && let Some(part) = self.library.part((file, part_idx))
                && let Some(field) = part.defaults.iter().find(|f| f.name.text == key)
            {
                let value = self.eval(parent_id, file, &field.value)?;
                return Ok(Some(value));
            }
            cur = parent.home;
        }
        Ok(None)
    }

    fn unknown(&self, scope: &Scope<'a>, name: &Name, from: usize) -> Found<Value> {
        if self.lost(scope, &name.text) {
            return Err(Halt);
        }
        let known = self.known(scope);
        let fix = nearest(&name.text, known.iter().copied()).map_or_else(
            || format!("`{}` has {}", scope.path, known.join(", ")),
            |near| format!("did you mean `{near}`?"),
        );
        self.fail(
            from,
            name.span,
            format!("`{}` has no `{}`", scope.path, name.text),
            fix,
        )
    }

    fn outer(&self, scope: &Scope<'a>, field: &'a Field) -> Found<Value> {
        let home = scope.home.ok_or(Halt)?;
        let file = self.scope(home)?.file;
        self.eval(home, file, &field.value)
    }

    fn stuff(&self, scope: &Scope<'a>, given: &'a Field) -> Found<Value> {
        let value = self.outer(scope, given)?;
        self.suits("text", &value, scope.home_file(self), given)?;
        Ok(value)
    }

    fn suits(&self, kind: &str, value: &Value, file: usize, field: &Field) -> Found<()> {
        let good = match kind {
            "any" => true,
            crate::kind::BEVEL => match value {
                Value::List(_) => true,
                Value::Number(size) => {
                    size.dims == crate::value::Quantity::length(0.0).dims
                        || (size.base == 0.0 && size.dims == [0; 5])
                }
                _ => false,
            },
            "flag" | "text" | "list" | "record" | "part" => value.what() == kind,
            _ => match (dims_of(kind), value) {
                (Some(dims), Value::Number(quantity)) => {
                    alike(quantity.dims, dims) || (quantity.base == 0.0 && quantity.dims == [0; 5])
                }
                _ => false,
            },
        };
        if good {
            return Ok(());
        }
        let fix = match kind {
            "length" => "give it a length such as 20 mm".to_owned(),
            "angle" => "give it an angle such as 30 deg".to_owned(),
            "flag" => "write true or false".to_owned(),
            crate::kind::BEVEL => {
                "write 2 mm, or [3 mm, 15 deg] for a length and its angle".to_owned()
            }
            _ => format!("give it a {kind}"),
        };
        self.fail(
            file,
            field.value.span,
            format!("`{}` needs {kind}, got {}", field.name.text, value.what()),
            fix,
        )
    }

    pub(super) fn input(
        &self,
        id: usize,
        scope: &Scope<'a>,
        input: &'a arc_syntax::Input,
    ) -> Found<Outcome> {
        let text = &input.name.text;
        let (kind, chain, type_name) = match &input.kind {
            Some(kind) => {
                let (base, chain) = self.resolve_kind_chain(scope.file, &kind.text, kind.span)?;
                (Some(base), chain, Some(kind.text.as_str()))
            }
            None => (None, Vec::new(), None),
        };
        if let Some(field) = scope.given(text) {
            let value = self.outer(scope, field)?;
            let kind = match (&kind, &input.value) {
                (Some(kind), _) => kind.clone(),
                (None, Some(default)) if !Self::expr_is_hole_pick(default) => self
                    .within(String::new(), || self.eval(id, scope.file, default))?
                    .what(),
                (None, _) => "any".to_owned(),
            };
            let exact = dims_of(&kind).is_none()
                && !["flag", "text", "list", "record", "part"].contains(&kind.as_str());
            let kind = if exact { "any" } else { &kind };
            self.suits(kind, &value, scope.home_file(self), field)?;
            if !chain.is_empty() {
                self.check_refinements(
                    scope,
                    type_name.unwrap_or(kind),
                    &chain,
                    &value,
                    scope.home_file(self),
                    field,
                )?;
            }
            return Ok(Outcome::Val(value.taken(dims_of(kind))));
        }
        if let Some(extra) = scope.extra.get(text) {
            return Ok(Outcome::Val(
                extra.clone().taken(kind.as_deref().and_then(dims_of)),
            ));
        }
        if let Some(default) = &input.value {
            if let ExprKind::HolePick { domain } = &default.kind {
                return self
                    .solve_hole(id, scope, &input.name, domain)
                    .map(Outcome::Val);
            }
            let out = self.eval_outcome(id, scope.file, default)?;
            if let (Some(kind), Outcome::Val(value)) = (kind, &out) {
                let field = Field {
                    name: input.name.clone(),
                    value: default.clone(),
                    origin: None,
                };
                self.suits(&kind, value, scope.file, &field)?;
                if !chain.is_empty() {
                    self.check_refinements(
                        scope,
                        type_name.unwrap_or(&kind),
                        &chain,
                        value,
                        scope.file,
                        &field,
                    )?;
                }
            }
            return Ok(out);
        }
        if self.quiet_absent.get() {
            return Ok(Outcome::Absent);
        }
        let kind = kind.unwrap_or_default();
        if scope.home.is_none() {
            if scope.gap == Gap::Quiet {
                return Err(Halt);
            }
            return self.fail(
                scope.file,
                input.name.span,
                format!("`{}` has no value for its input `{text}`", scope.name),
                "give it a default, or use the part inside another part",
            );
        }
        self.fail(
            scope.home_file(self),
            scope.span,
            format!("`{}` needs `{text}`", scope.name),
            format!("add {text} = ... (a {kind})"),
        )
    }
}
