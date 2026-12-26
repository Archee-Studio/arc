use arc_design::{
    FUNCTIONS, Function, HINTS, Hint, Holds, JOINS, Kind, Library, Of, Parsed, SIDES, Slot, Word,
    beside,
};
use arc_syntax::{Expr, ExprKind, Field, Join, Member, Name, Rule, Span};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Symbol {
    File(String),
    Part {
        file: String,
        part: String,
    },
    Member {
        file: String,
        part: String,
        name: String,
    },
    Rule(usize),
    Bind {
        rule: usize,
        binding: usize,
    },
}

pub(crate) type Spot = (String, Span);

#[derive(Clone, Debug)]
pub(crate) enum What {
    Known(Symbol),
    Solid(&'static Kind),
    Slot(&'static Slot, Option<Spot>),
    Face,
    Function(&'static Function),
    Word(&'static Word),
    Data(Option<Spot>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Made,
    Used,
}

#[derive(Clone, Debug)]
pub(crate) struct Mark {
    pub(crate) span: Span,
    pub(crate) what: What,
    pub(crate) role: Role,
    pub(crate) part: Option<usize>,
    pub(crate) trail: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Home<'l> {
    pub(crate) library: &'l Library,
    pub(crate) file: usize,
    pub(crate) part: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Ty<'l> {
    Part(Home<'l>),
    Solid(&'static Kind, Option<(Home<'l>, &'l [Field])>),
    Data(Home<'l>, &'l [Field]),
    Blank,
}

const DEEP: usize = 8;

pub(crate) fn faces(kind: &Kind) -> impl Iterator<Item = &'static str> {
    let other = SIDES.iter().filter(|side| !kind.faces.contains(side));
    kind.faces.iter().chain(other).copied()
}

impl<'l> Home<'l> {
    pub(crate) fn name(self) -> &'l str {
        let loaded = self.library.files.get(self.file);
        loaded.map_or("", |loaded| loaded.source.name.as_str())
    }

    pub(crate) fn body(self) -> Option<&'l arc_syntax::Part> {
        self.library.part((self.file, self.part))
    }

    pub(crate) fn has(self, name: &str) -> bool {
        self.body().is_some_and(|part| part.member(name).is_some())
    }

    pub(crate) fn made(self, field: &'l Field) -> Option<(&'l Name, &'l [Field], Ty<'l>)> {
        let (of, given) = self
            .library
            .made(self.file, field, &|name| self.has(name))?;
        Some((of, given, self.ty(&of.text, given)))
    }

    pub(crate) fn ty(self, of: &str, given: &'l [Field]) -> Ty<'l> {
        match self.library.of(self.file, of) {
            Some(Of::Part(file, part)) => Ty::Part(Self { file, part, ..self }),
            Some(Of::Solid(kind)) => Ty::Solid(kind, Some((self, given))),
            None => Ty::Blank,
        }
    }

    fn symbol(self, name: &str) -> Symbol {
        Symbol::Member {
            file: self.name().to_owned(),
            part: self
                .body()
                .map_or_else(String::new, |part| part.name.text.clone()),
            name: name.to_owned(),
        }
    }

    fn value(self, expr: &'l Expr, deep: usize) -> Ty<'l> {
        match &expr.kind {
            ExprKind::Record { of: None, fields } => Ty::Data(self, fields),
            ExprKind::Path(path) if deep < DEEP => {
                let names = path.names.iter().map(|name| name.text.as_str());
                self.chain(names, deep + 1)
            }
            _ => Ty::Blank,
        }
    }

    fn member(self, name: &str, deep: usize) -> Ty<'l> {
        match self.body().and_then(|part| part.member(name)) {
            Some(Member::Set(field)) => match self.made(field) {
                Some((.., ty)) => ty,
                None => self.value(&field.value, deep),
            },
            Some(Member::Let(field)) => self.value(&field.value, deep),
            Some(Member::In(input)) => input
                .value
                .as_ref()
                .map_or(Ty::Blank, |value| self.value(value, deep)),
            _ => Ty::Blank,
        }
    }

    fn chain<'n>(self, names: impl Iterator<Item = &'n str>, deep: usize) -> Ty<'l> {
        let mut ty = Ty::Part(self);
        for name in names {
            let Some((_, next)) = ty.step(name, deep) else {
                return Ty::Blank;
            };
            ty = next;
        }
        ty
    }

    pub(crate) fn reach<'n>(self, names: impl Iterator<Item = &'n str>) -> Ty<'l> {
        self.chain(names, 0)
    }
}

impl<'l> Ty<'l> {
    pub(crate) fn step(self, name: &str, deep: usize) -> Option<(What, Self)> {
        match self {
            Self::Part(home) if home.has(name) => {
                Some((What::Known(home.symbol(name)), home.member(name, deep)))
            }
            Self::Part(_) => ["start", "end"]
                .contains(&name)
                .then_some((What::Face, Self::Blank)),
            Self::Solid(kind, given) => {
                let Some(slot) = kind.slots.iter().find(|slot| slot.name == name) else {
                    return kind.has_face(name).then_some((What::Face, Self::Blank));
                };
                let at = given.and_then(|(home, fields)| {
                    let field = fields.iter().find(|field| field.name.text == name)?;
                    Some((home.name().to_owned(), field.name.span))
                });
                Some((What::Slot(slot, at), Self::Blank))
            }
            Self::Data(home, fields) => {
                let field = fields.iter().find(|field| field.name.text == name)?;
                let at = (home.name().to_owned(), field.name.span);
                Some((What::Data(Some(at)), home.value(&field.value, deep)))
            }
            Self::Blank => None,
        }
    }
}

struct Walk<'l> {
    home: Option<Home<'l>>,
    binds: Vec<(&'l Name, Ty<'l>)>,
    rule: usize,
    hints: &'static [Hint],
    marks: Vec<Mark>,
    scratch: Vec<(&'l str, Span)>,
}

impl<'l> Walk<'l> {
    fn mark(&mut self, span: Span, what: What, role: Role, trail: &[&str]) {
        self.marks.push(Mark {
            span,
            what,
            role,
            part: self.home.map(|home| home.part),
            trail: trail.iter().map(|name| (*name).to_owned()).collect(),
        });
    }

    fn steps(&mut self, names: &[(&'l str, Span)]) {
        let Some(((first, span), rest)) = names.split_first() else {
            return;
        };
        let bound = self
            .binds
            .iter()
            .enumerate()
            .find(|(_, (name, _))| name.text == *first);
        let found = match (bound, self.home) {
            (Some((binding, (_, ty))), _) => {
                let bind = Symbol::Bind {
                    rule: self.rule,
                    binding,
                };
                Some((What::Known(bind), *ty))
            }
            (None, Some(home)) if home.has(first) => Ty::Part(home).step(first, 0),
            _ => None,
        };
        let Some((what, mut ty)) = found else {
            return;
        };
        let mut trail = vec![*first];
        self.mark(*span, what, Role::Used, &trail);
        for (name, span) in rest {
            let next = ty.step(name, 0);
            trail.push(name);
            let (what, after) = next.unwrap_or((What::Data(None), Ty::Blank));
            self.mark(*span, what, Role::Used, &trail);
            ty = after;
        }
    }

    fn path(&mut self, path: &'l arc_syntax::Path) {
        let mut names = std::mem::take(&mut self.scratch);
        names.clear();
        names.extend(path.names.iter().map(|n| (n.text.as_str(), n.span)));
        self.steps(&names);
        self.scratch = names;
    }

    fn quoted(&mut self, expr: &'l Expr) {
        match &expr.kind {
            ExprKind::List(items) => {
                for item in items {
                    self.quoted(item);
                }
            }
            ExprKind::Text(text) => {
                if expr.span.end.saturating_sub(expr.span.start) != text.len() + 2 {
                    return;
                }
                let mut at = expr.span.start + 1;
                let mut names = std::mem::take(&mut self.scratch);
                names.clear();
                for name in text.split('.') {
                    let end = at + name.len();
                    names.push((name, Span { start: at, end }));
                    at = end + 1;
                }
                self.steps(&names);
                self.scratch = names;
            }
            _ => {}
        }
    }

    fn hinted(&mut self, words: &'static [Word], expr: &'l Expr) {
        match &expr.kind {
            ExprKind::List(items) => {
                for item in items {
                    self.hinted(words, item);
                }
            }
            ExprKind::Record { of: None, fields } => {
                for field in fields {
                    let word = words.iter().find(|word| word.name == field.name.text);
                    let Some(word) = word else {
                        self.expr(&field.value);
                        continue;
                    };
                    self.mark(field.name.span, What::Word(word), Role::Used, &[]);
                    match word.holds {
                        Holds::Record(inner) => self.hinted(inner, &field.value),
                        Holds::Place => self.quoted(&field.value),
                        Holds::Plain(_) | Holds::One(_) => self.expr(&field.value),
                    }
                }
            }
            _ => self.expr(expr),
        }
    }

    fn expr(&mut self, expr: &'l Expr) {
        match &expr.kind {
            ExprKind::Path(path) => self.path(path),
            ExprKind::List(items) => items.iter().for_each(|item| self.expr(item)),
            ExprKind::Record { fields, .. } => {
                fields.iter().for_each(|field| self.expr(&field.value));
            }
            ExprKind::Call { name, args } => {
                let known = FUNCTIONS.iter().find(|known| known.name == name.text);
                if let Some(known) = known {
                    self.mark(name.span, What::Function(known), Role::Used, &[]);
                }
                args.iter().for_each(|arg| self.expr(arg));
            }
            ExprKind::Negate(inner)
            | ExprKind::Not(inner)
            | ExprKind::Convert { value: inner, .. }
            | ExprKind::HolePick { domain: inner } => self.expr(inner),
            ExprKind::Binary(_, a, b)
            | ExprKind::In {
                value: a,
                target: b,
            }
            | ExprKind::Coalesce(a, b)
            | ExprKind::With { scope: a, body: b } => {
                self.expr(a);
                self.expr(b);
            }
            ExprKind::Spread { items, .. } => {
                items.iter().for_each(|item| match item {
                    arc_syntax::RecordItem::Spread(expr) => self.expr(expr),
                    arc_syntax::RecordItem::Field(field) => self.expr(&field.value),
                });
            }
            ExprKind::Tolerance {
                nominal,
                upper,
                lower,
                ..
            } => {
                self.expr(nominal);
                self.expr(upper);
                self.expr(lower);
            }
            ExprKind::Comp { body, clauses } => {
                self.expr(body);
                for clause in clauses {
                    self.expr(&clause.iter);
                    clause.guards.iter().for_each(|g| self.expr(g));
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.expr(s);
                }
                if let Some(e) = end {
                    self.expr(e);
                }
            }
            ExprKind::Match { value, arms } => {
                self.expr(value);
                for arm in arms {
                    for pat in &arm.patterns {
                        match pat {
                            arc_syntax::Pattern::Wild => {}
                            arc_syntax::Pattern::Value(expr) => self.expr(expr),
                            arc_syntax::Pattern::Range { start, end, .. } => {
                                if let Some(s) = start {
                                    self.expr(s);
                                }
                                if let Some(e) = end {
                                    self.expr(e);
                                }
                            }
                        }
                    }
                    self.expr(&arm.body);
                }
            }
            ExprKind::Approx {
                left, right, tol, ..
            } => {
                self.expr(left);
                self.expr(right);
                self.expr(tol);
            }
            ExprKind::Anchor(path) => self.path(path),
            ExprKind::Where { body, bindings } => {
                for field in bindings {
                    self.expr(&field.value);
                }
                self.expr(body);
            }
            ExprKind::Number { .. }
            | ExprKind::Text(_)
            | ExprKind::Flag(_)
            | ExprKind::None
            | ExprKind::Hole => {}
        }
    }

    fn set(&mut self, home: Home<'l>, field: &'l Field) {
        let own = field.name.text.as_str();
        self.mark(
            field.name.span,
            What::Known(home.symbol(own)),
            Role::Made,
            &[own],
        );
        if let Some(hint) = self.hints.iter().find(|hint| hint.name == own) {
            self.hinted(hint.words, &field.value);
            return;
        }
        let Some((of, given, ty)) = home.made(field) else {
            self.expr(&field.value);
            return;
        };
        match ty {
            Ty::Part(target) => {
                let part = Symbol::Part {
                    file: target.name().to_owned(),
                    part: of.text.clone(),
                };
                self.mark(of.span, What::Known(part), Role::Used, &[own]);
            }
            Ty::Solid(kind, _) => self.mark(of.span, What::Solid(kind), Role::Used, &[own]),
            Ty::Data(..) | Ty::Blank => {}
        }
        for field in given {
            let name = field.name.text.as_str();
            let hint = self.hints.iter().find(|hint| hint.name == name);
            let input = |target: Home<'_>| {
                let member = target.body().and_then(|part| part.member(name));
                matches!(member, Some(Member::In(_)))
            };
            match (ty, hint) {
                (Ty::Part(target), _) if input(target) => {
                    let what = What::Known(target.symbol(name));
                    self.mark(field.name.span, what, Role::Used, &[own, name]);
                }
                (_, Some(hint)) if HINTS.contains(&name) => {
                    self.hinted(hint.words, &field.value);
                    continue;
                }
                (Ty::Solid(kind, _), _) => {
                    if let Some(slot) = kind.slots.iter().find(|slot| slot.name == name) {
                        let what = What::Slot(slot, None);
                        self.mark(field.name.span, what, Role::Used, &[own, name]);
                    }
                }
                _ => {}
            }
            self.expr(&field.value);
        }
    }

    fn join(&mut self, join: &'l Join) {
        for path in &join.chain {
            self.path(path);
        }
        if let Some((_, path)) = &join.host {
            self.path(path);
        }
        for path in &join.also {
            self.path(path);
        }
        for field in &join.fields {
            if let Some(word) = JOINS.iter().find(|word| word.name == field.name.text) {
                self.mark(field.name.span, What::Word(word), Role::Used, &[]);
            }
            self.expr(&field.value);
        }
    }

    fn member(&mut self, home: Home<'l>, member: &'l Member) {
        match member {
            Member::In(input) => {
                let own = input.name.text.as_str();
                let what = What::Known(home.symbol(own));
                self.mark(input.name.span, what, Role::Made, &[own]);
                if let Some(value) = &input.value {
                    self.expr(value);
                }
            }
            Member::Let(field) | Member::Seal(field) => {
                let own = field.name.text.as_str();
                let what = What::Known(home.symbol(own));
                self.mark(field.name.span, what, Role::Made, &[own]);
                self.expr(&field.value);
            }
            Member::Set(field) => self.set(home, field),
            Member::Join(join) => self.join(join),
            Member::Check { test, .. } => self.expr(test),
            Member::When { cond, members, .. } => {
                self.expr(cond);
                for inner in members {
                    self.member(home, inner);
                }
            }
        }
    }

    fn rule(&mut self, rule: &'l Rule, far: &'l [Library]) {
        self.binds.clear();
        let what = What::Known(Symbol::Rule(self.rule));
        self.mark(rule.name.span, what, Role::Made, &[]);
        for (binding, (name, kind)) in rule.binds.iter().enumerate() {
            let ty = named(far, &kind.text);
            let bind = Symbol::Bind {
                rule: self.rule,
                binding,
            };
            self.mark(name.span, What::Known(bind), Role::Made, &[]);
            match ty {
                Ty::Part(target) => {
                    let part = Symbol::Part {
                        file: target.name().to_owned(),
                        part: kind.text.clone(),
                    };
                    self.mark(kind.span, What::Known(part), Role::Used, &[]);
                }
                Ty::Solid(solid, _) => {
                    self.mark(kind.span, What::Solid(solid), Role::Used, &[]);
                }
                Ty::Data(..) | Ty::Blank => {}
            }
            self.binds.push((name, ty));
        }
        for test in rule.filters.iter().chain(&rule.checks) {
            self.expr(test);
        }
    }
}

pub(crate) fn named<'l>(far: &'l [Library], kind: &str) -> Ty<'l> {
    let solid = arc_design::KINDS.iter().find(|known| known.name == kind);
    if let Some(solid) = solid {
        return Ty::Solid(solid, None);
    }
    let found = far.iter().find_map(|library| {
        let file = library.root();
        let parts = &library.files.get(file)?.file.parts;
        let part = parts.iter().position(|part| part.name.text == kind)?;
        Some(Home {
            library,
            file,
            part,
        })
    });
    found.map_or(Ty::Blank, Ty::Part)
}

pub(crate) fn marks<'l>(
    parsed: &'l Parsed,
    library: Option<&'l Library>,
    far: &'l [Library],
    hints: &'static [Hint],
) -> Vec<Mark> {
    let mut walk = Walk {
        home: None,
        binds: Vec::new(),
        rule: 0,
        hints,
        marks: Vec::new(),
        scratch: Vec::new(),
    };
    let name = parsed.source.name.as_str();
    for import in &parsed.file.uses {
        let target = Symbol::File(beside(name, &import.text));
        walk.mark(import.span, What::Known(target), Role::Used, &[]);
    }
    for (at, part) in parsed.file.parts.iter().enumerate() {
        let Some(library) = library else { continue };
        let home = Home {
            library,
            file: library.root(),
            part: at,
        };
        walk.home = Some(home);
        let what = What::Known(Symbol::Part {
            file: name.to_owned(),
            part: part.name.text.clone(),
        });
        walk.mark(part.name.span, what, Role::Made, &[]);
        for member in &part.members {
            walk.member(home, member);
        }
    }
    walk.home = None;
    for (index, rule) in parsed.file.rules.iter().enumerate() {
        walk.rule = index;
        walk.rule(rule, far);
    }
    walk.marks.sort_by_key(|mark| mark.span.start);
    walk.marks
}

#[cfg(test)]
#[path = "names.test.rs"]
mod tests;
