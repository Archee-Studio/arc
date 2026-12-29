use super::{Parsed, Parser, Stop};
use crate::ast::{Act, Change, Deed, Name, Rule, Touch};

pub(super) const CLAUSES: [&str; 4] = ["for", "where", "check", "say"];
pub(super) const DEEDS: [&str; 11] = [
    "set", "move", "copy", "delete", "add", "cut", "extend", "corner", "stretch", "align",
    "renumber",
];

impl Parser<'_> {
    pub(super) fn rule(&mut self) -> Parsed<Rule> {
        let name = self.name("a rule name")?;
        let mut rule = Rule {
            name,
            binds: Vec::new(),
            filters: Vec::new(),
            checks: Vec::new(),
            say: None,
        };
        let before = self.reports.len();
        let closed = self.block(|parser| parser.clause(&mut rule), |_| {});
        if self.reports.len() > before {
            return if rule.binds.is_empty() {
                closed.and(Err(Stop))
            } else {
                Ok(rule)
            };
        }
        if rule.binds.is_empty() || rule.checks.is_empty() {
            let text = rule.name.text.clone();
            return self.fail(
                rule.name.span,
                format!("rule `{text}` needs a `for` and a `check`"),
                "write `for p in cylinder` and `check p.d > 5 mm`",
            );
        }
        Ok(rule)
    }

    fn clause(&mut self, rule: &mut Rule) -> Parsed<()> {
        if self.word("for") {
            loop {
                let name = self.name("a name")?;
                if !self.word("in") {
                    let span = self.span();
                    return self.fail(
                        span,
                        "expected `in`",
                        "write `for p in cylinder` or `for p in part`",
                    );
                }
                let kind = self.name("a part or solid name")?;
                rule.binds.push((name, kind));
                if !self.eat(",") {
                    return Ok(());
                }
            }
        }
        if self.word("where") {
            let test = self.expr()?;
            rule.filters.push(test);
        } else if self.word("check") {
            let test = self.compared()?;
            rule.checks.push(test);
        } else if self.word("say") {
            rule.say = Some(self.text("the message")?);
        } else {
            let span = self.span();
            let found = self.found();
            return self.fail(
                span,
                format!("{found} starts no line of a rule"),
                format!("a rule uses {}", CLAUSES.join(", ")),
            );
        }
        Ok(())
    }

    pub(super) fn change(&mut self) -> Parsed<Change> {
        let name = self.name("a name for the change")?;
        let mut change = Change {
            name,
            bind: None,
            filters: Vec::new(),
            picks: Vec::new(),
            checks: Vec::new(),
            acts: Vec::new(),
        };
        let before = self.reports.len();
        let closed = self.block(|parser| parser.line(&mut change), |_| {});
        if self.reports.len() > before {
            return closed.map(|()| change);
        }
        let lone = change.acts.iter().all(|act| act.deed == Deed::Add) && !change.acts.is_empty();
        if change.bind.is_none() && !lone {
            let text = change.name.text.clone();
            return self.fail(
                change.name.span,
                format!("change `{text}` does not say what it is for"),
                "write `for c in circle` first; only `add` works without it",
            );
        }
        Ok(change)
    }

    fn pair(&mut self) -> Parsed<(Name, Name)> {
        let name = self.name("a name")?;
        if !self.word("in") {
            let span = self.span();
            return self.fail(span, "expected `in`", "write `for c in circle`");
        }
        Ok((name, self.name("a kind such as circle, text or entity")?))
    }

    fn line(&mut self, change: &mut Change) -> Parsed<()> {
        let start = self.span();
        if self.word("for") {
            let pair = self.pair()?;
            if change.bind.is_some() {
                return self.fail(
                    pair.0.span,
                    "a change looks at one kind at a time",
                    "write a second change",
                );
            }
            change.bind = Some(pair);
            return Ok(());
        }
        if self.word("where") {
            let test = self.expr()?;
            change.filters.push(test);
            return Ok(());
        }
        if self.word("check") {
            let test = self.compared()?;
            change.checks.push(test);
            return Ok(());
        }
        if let Some(touch) = Touch::ALL.into_iter().find(|own| self.word(own.text())) {
            let area = self.expr()?;
            change.picks.push((touch, area));
            return Ok(());
        }
        let Some(deed) = Deed::ALL.into_iter().find(|deed| self.word(deed.text())) else {
            let span = self.span();
            let found = self.found();
            return self.fail(
                span,
                format!("{found} starts no line of a change"),
                format!(
                    "a change uses for, where, across, inside, touching, check, {}",
                    DEEDS.join(", ")
                ),
            );
        };
        let on = self.name("a name")?;
        let fields = if self.eat("{") {
            self.fields()?
        } else {
            Vec::new()
        };
        self.bare(&fields);
        let span = start.to(self.last());
        let bare = matches!(deed, Deed::Align | Deed::Renumber) && fields.is_empty();
        if !bare && fields.is_empty() != (deed == Deed::Delete) {
            let (message, fix) = if fields.is_empty() {
                (
                    "this line changes nothing",
                    "write its fields, as in `set c { d = 55 mm }`",
                )
            } else {
                ("`delete` takes no fields", "write `delete c`")
            };
            return self.fail(span, message, fix);
        }
        change.acts.push(Act {
            deed,
            on,
            fields,
            span,
        });
        Ok(())
    }
}
