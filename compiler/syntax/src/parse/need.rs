use super::{Parsed, Parser, Stop};
use crate::ast::Need;
use crate::lexer::Span;

const NEED_FIELDS: [&str; 5] = ["must", "given_by", "verified_by", "rule", "check"];

fn assign(slot: &mut Option<(String, Span)>, value: String, span: Span) -> bool {
    if slot.is_some() {
        return false;
    }
    *slot = Some((value, span));
    true
}

impl Parser<'_> {
    pub(super) fn need_block(&mut self) -> Parsed<Need> {
        let name = self.name("a need identifier")?;
        let mut need = Need {
            name,
            must: None,
            given_by: None,
            verified_by: None,
            rule: None,
            check: None,
        };
        let before = self.reports.len();
        let closed = self.block(|parser| parser.need_field(&mut need), |_| {});
        if self.reports.len() > before {
            return closed.and(Err(Stop));
        }
        let missing = [
            ("must", need.must.is_none()),
            ("given_by", need.given_by.is_none()),
            ("verified_by", need.verified_by.is_none()),
        ];
        for (field, absent) in missing {
            if absent {
                let id = need.name.text.clone();
                self.reports.push(self.reporter.report(
                    need.name.span,
                    format!("need `{id}` is missing `{field}`"),
                    format!("add `{field} = \"...\"` inside `need {id}`"),
                ));
            }
        }
        if self.reports.len() > before {
            return Err(Stop);
        }
        Ok(need)
    }

    fn need_field(&mut self, need: &mut Need) -> Parsed<()> {
        let field = self.name("a need field name")?;
        if self
            .need("=", "write the field as name = \"value\"")
            .is_err()
        {
            self.stuck = true;
            return Err(Stop);
        }
        let value_span = self.span();
        let text = self.text(&format!("`{}`", field.text))?;
        let span = field.span.to(value_span);
        if text.trim().is_empty() {
            let id = need.name.text.clone();
            return self.fail(
                value_span,
                format!("`{}` in need `{id}` cannot be empty", field.text),
                "write a non-empty value in quotes",
            );
        }
        let slot = match field.text.as_str() {
            "must" => &mut need.must,
            "given_by" => &mut need.given_by,
            "verified_by" => &mut need.verified_by,
            "rule" => &mut need.rule,
            "check" => &mut need.check,
            other => {
                let id = need.name.text.clone();
                let fix = crate::report::nearest(other, NEED_FIELDS).map_or_else(
                    || format!("a need uses {}", NEED_FIELDS.join(", ")),
                    |near| format!("did you mean `{near}`?"),
                );
                return self.fail(
                    field.span,
                    format!("unknown field `{other}` in need `{id}`"),
                    fix,
                );
            }
        };
        if !assign(slot, text, span) {
            let id = need.name.text.clone();
            return self.fail(
                field.span,
                format!("`{}` is given twice in need `{id}`", field.text),
                "keep one of them",
            );
        }
        Ok(())
    }
}
