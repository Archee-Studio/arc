use arc_design::{Node, Quantity, Value};
use arc_syntax::{Expr, ExprKind, Op, Path};

use super::piece::Math;
use super::reach::Reach;
use super::sign::{Key, Signs};
use super::speech::Speech;
use super::trim::live;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Words {
    Names,
    Values,
}

pub(super) struct Writer<'w, 'g, 'd> {
    pub(super) reach: &'w Reach<'g, 'd>,
    pub(super) signs: &'w Signs<'d>,
    pub(super) speech: Speech,
    pub(super) scope: &'d Node,
    pub(super) words: Words,
}

const fn rank(op: Op) -> u8 {
    match op {
        Op::Or => 0,
        Op::And => 1,
        Op::Equal | Op::Differ | Op::Less | Op::AtMost | Op::More | Op::AtLeast => 2,
        Op::Add | Op::Sub => 3,
        Op::Mul | Op::Div => 4,
        Op::Power => 5,
    }
}

const fn mark(op: Op) -> char {
    match op {
        Op::Or => '\u{2228}',
        Op::And => '\u{2227}',
        Op::Equal => '=',
        Op::Differ => '\u{2260}',
        Op::Less => '<',
        Op::AtMost => '\u{2264}',
        Op::More => '>',
        Op::AtLeast => '\u{2265}',
        Op::Sub => '\u{2212}',
        _ => '+',
    }
}

fn wrapped(inner: Math) -> Math {
    Math::Wrap('(', Box::new(inner), ')')
}

fn unity(expr: &Expr) -> bool {
    let turning = |unit: &arc_syntax::Unit| unit.dims[..4] == [0; 4];
    matches!(&expr.kind, ExprKind::Number { value, unit: Some(unit), .. }
        if value.total_cmp(&1.0).is_eq() && turning(unit))
}

pub(super) fn amount(speech: Speech, number: &Quantity) -> Math {
    let (digits, unit) = speech.measure(number);
    Math::Amount(digits, unit)
}

impl Writer<'_, '_, '_> {
    const fn named(&self) -> Self {
        Self {
            words: Words::Names,
            ..*self
        }
    }

    fn key(&self, path: &Path) -> Option<Key> {
        let found = self.reach.point(self.scope, path)?;
        Some(found.key())
    }

    fn leaf(&self, path: &Path) -> Math {
        if path.text() == "pi" {
            return Math::Sign("pi".to_owned(), Vec::new());
        }
        if self.words == Words::Values {
            match self.reach.graph.value(self.scope, path) {
                Some(Value::Number(number)) if number.base < 0.0 => {
                    return wrapped(amount(self.speech, number));
                }
                Some(Value::Number(number)) => return amount(self.speech, number),
                Some(Value::Text(text)) => return Math::Text(self.speech.name_or(text)),
                _ => {}
            }
        }
        let sign = self.key(path).and_then(|key| self.signs.get(&key));
        sign.cloned().unwrap_or_else(|| {
            let last = path.names.last().map_or("", |name| name.text.as_str());
            Math::Text(self.speech.name(last))
        })
    }

    fn under(&self, expr: &Expr, least: u8) -> Math {
        let inner = self.expr(expr);
        let wrap = match &expr.kind {
            ExprKind::Binary(Op::Div, ..) => false,
            ExprKind::Binary(op, ..) => rank(*op) < least,
            ExprKind::Negate(_) | ExprKind::Not(_) => true,
            _ => false,
        };
        if wrap { wrapped(inner) } else { inner }
    }

    fn parts<'e>(&self, expr: &'e Expr, over: &mut Vec<&'e Expr>, under: &mut Vec<&'e Expr>) {
        match &expr.kind {
            ExprKind::Binary(Op::Mul, a, b) => {
                self.parts(a, over, under);
                self.parts(b, over, under);
            }
            ExprKind::Binary(Op::Div, a, b) => {
                self.parts(a, over, under);
                self.parts(b, under, over);
            }
            _ if unity(expr) => {}
            _ => over.push(expr),
        }
    }

    fn product(&self, expr: &Expr) -> Math {
        let (mut over, mut under) = (Vec::new(), Vec::new());
        self.parts(expr, &mut over, &mut under);
        let side = |all: &[&Expr]| match all {
            [] => Math::Text("1".to_owned()),
            [one] => self.expr(one),
            all => Math::join(all.iter().map(|one| self.under(one, 4)).collect(), '\u{b7}'),
        };
        if under.is_empty() {
            return match over.as_slice() {
                [one] => self.under(one, 4),
                _ => side(&over),
            };
        }
        Math::Over(Box::new(side(&over)), Box::new(side(&under)))
    }

    fn stepped(&self, [open, close]: [char; 2], one: &Expr, step: Option<&Expr>) -> Math {
        let inner = self.expr(one);
        let single = |step: &&Expr| match &step.kind {
            ExprKind::Number { value, .. } => value.total_cmp(&1.0).is_eq(),
            _ => false,
        };
        let Some(step) = step.filter(|step| !single(step)) else {
            return Math::Wrap(open, Box::new(inner), close);
        };
        let steps = Math::Over(Box::new(inner), Box::new(self.expr(step)));
        let whole = Math::Wrap(open, Box::new(steps), close);
        Math::join(vec![self.under(step, 4), whole], '\u{b7}')
    }

    fn call(&self, name: &str, args: &[Expr]) -> Math {
        match (name, args) {
            ("sqrt", [one]) => Math::Root(Box::new(self.expr(one))),
            ("abs", [one]) => Math::Wrap('|', Box::new(self.expr(one)), '|'),
            ("ceil", [one, step @ ..]) => self.stepped(['\u{2308}', '\u{2309}'], one, step.first()),
            ("floor", [one, step @ ..]) => {
                self.stepped(['\u{230a}', '\u{230b}'], one, step.first())
            }
            ("round", [one, ..]) => self.expr(one),
            ("max" | "min", args) => {
                let mut known = Vec::new();
                let mut kept = Vec::new();
                for arg in args {
                    let sign = self.named().expr(arg);
                    if !known.contains(&sign) {
                        known.push(sign);
                        kept.push(self.expr(arg));
                    }
                }
                match kept.pop() {
                    Some(one) if kept.is_empty() => one,
                    last => {
                        kept.extend(last);
                        Math::Call(name.to_owned(), kept)
                    }
                }
            }
            (name, args) => {
                let args = args.iter().map(|arg| self.expr(arg)).collect();
                Math::Call(name.to_owned(), args)
            }
        }
    }

    pub(super) fn expr(&self, expr: &Expr) -> Math {
        match &expr.kind {
            ExprKind::Number { value, unit, .. } => {
                let digits = Quantity::plain(*value).shown().0;
                let unit = unit
                    .as_ref()
                    .map_or_else(String::new, |unit| unit.name.clone());
                Math::Amount(self.speech.digits(&digits), self.speech.unit(&unit))
            }
            ExprKind::Text(text) => Math::Text(self.speech.name_or(text)),
            ExprKind::Flag(flag) => Math::Text(self.speech.say(if *flag { "yes" } else { "no" })),
            ExprKind::Path(path) => self.leaf(path),
            ExprKind::Negate(inner) => {
                Math::row(vec![Math::Mark('\u{2212}'), self.under(inner, 4)])
            }
            ExprKind::Not(inner) => Math::row(vec![Math::Mark('\u{ac}'), self.under(inner, 6)]),
            ExprKind::Binary(Op::Mul | Op::Div, ..) => self.product(expr),
            ExprKind::Binary(Op::Power, a, b) => {
                let base = self.expr(a);
                let plain = matches!(&base, Math::Sign(_, subs) if subs.is_empty())
                    || matches!(&base, Math::Amount(_, unit) if unit.is_empty())
                    || matches!(&base, Math::Wrap(..) | Math::Sign(..));
                let base = if plain { base } else { wrapped(base) };
                Math::Power(Box::new(base), Box::new(self.expr(b)))
            }
            ExprKind::Binary(op, a, b) => {
                let least = rank(*op);
                let right = self.under(b, least + u8::from(*op == Op::Sub));
                Math::row(vec![self.under(a, least), Math::Mark(mark(*op)), right])
            }
            ExprKind::Call { name, args } => self.call(&name.text, args),
            _ => Math::Text("\u{2026}".to_owned()),
        }
    }

    pub(super) fn text(&self, text: &str) -> Option<Math> {
        Some(self.expr(&live(self.reach.graph, self.scope, text)?))
    }
}
