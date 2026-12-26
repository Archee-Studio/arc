use arc_syntax::{
    ArcVersion, CompClause, Expr, ExprKind, Field, Join, MatchArm, Member, Origin, Part, Pattern,
    Place, RecordItem,
};

pub(crate) fn render_part_members(part: &Part) -> Vec<String> {
    part.members.iter().map(render_member).collect()
}

pub(crate) fn render_file(
    version: Option<ArcVersion>,
    uses: &[String],
    parts: &[(String, Vec<String>)],
) -> String {
    let mut out = String::new();
    if let Some(ver) = version {
        out.push_str("arc ");
        out.push_str(&ver.to_string());
        out.push('\n');
    }
    if !uses.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        for item in uses {
            out.push_str("use ");
            out.push_str(item);
            out.push('\n');
        }
    }
    for (name, members) in parts {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str("part ");
        out.push_str(name);
        out.push_str(" {\n");
        for line in members {
            out.push_str("  ");
            out.push_str(line);
            out.push('\n');
        }
        out.push_str("}\n");
    }
    out
}

pub(crate) fn render_member(member: &Member) -> String {
    match member {
        Member::In(input) => {
            let mut out = String::from("in ");
            out.push_str(&input.name.text);
            if let Some(kind) = &input.kind {
                out.push_str(": ");
                out.push_str(&kind.text);
            }
            if let Some(val) = &input.value {
                out.push_str(" = ");
                out.push_str(&render_expr(val));
            }
            push_origin(&mut out, input.origin.as_ref());
            out
        }
        Member::Let(field) => {
            let mut out = String::from("let ");
            push_field(&mut out, field);
            out
        }
        Member::Set(field) => {
            let mut out = String::new();
            push_field(&mut out, field);
            out
        }
        Member::Seal(field) => {
            let mut out = String::from("seal ");
            push_field(&mut out, field);
            out
        }
        Member::Join(join) => render_join(join),
        Member::Check { label, test, say } => {
            let mut out = String::from("check ");
            if let Some(name) = label {
                out.push_str(&name.text);
                out.push_str(": ");
            }
            out.push_str(&render_expr(test));
            if let Some(msg) = say {
                out.push_str(", ");
                out.push_str(&quote_str(msg));
            }
            out
        }
        Member::When { cond, members, .. } => {
            let mut out = format!("when {} {{ ", render_expr(cond));
            let inner: Vec<String> = members.iter().map(render_member).collect();
            out.push_str(&inner.join("; "));
            out.push_str(" }");
            out
        }
    }
}

fn push_field(out: &mut String, field: &Field) {
    out.push_str(&field.name.text);
    out.push_str(" = ");
    out.push_str(&render_expr(&field.value));
    push_origin(out, field.origin.as_ref());
}

fn push_origin(out: &mut String, origin: Option<&Origin>) {
    if let Some(origin) = origin {
        out.push(' ');
        out.push_str(origin.basis.text());
        out.push(' ');
        out.push_str(&quote_str(&origin.reason));
    }
}

fn render_join(join: &Join) -> String {
    let mut out = String::from("join ");
    let chain = join
        .chain
        .iter()
        .map(arc_syntax::Path::text)
        .collect::<Vec<_>>()
        .join(", ");
    out.push_str(&chain);
    if let Some((place, path)) = &join.host {
        let kw = match place {
            Place::On => "on",
            Place::In => "in",
            Place::Through => "through",
        };
        out.push(' ');
        out.push_str(kw);
        out.push(' ');
        out.push_str(&path.text());
    }
    for extra in &join.also {
        out.push_str(", ");
        out.push_str(&extra.text());
    }
    if !join.fields.is_empty() {
        out.push_str(" { ");
        let mut sorted: Vec<&Field> = join.fields.iter().collect();
        sorted.sort_by(|a, b| a.name.text.cmp(&b.name.text));
        let body: Vec<String> = sorted.into_iter().map(render_field_plain).collect();
        out.push_str(&body.join(", "));
        out.push_str(" }");
    }
    if let Some(cond) = &join.when {
        out.push_str(" when ");
        out.push_str(&render_expr(cond));
    }
    out
}

fn render_field_plain(field: &Field) -> String {
    let mut out = String::new();
    push_field(&mut out, field);
    out
}

pub(crate) fn render_expr(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Number { value, unit, fit } => {
            let mut out = format!("{value}");
            if let Some(u) = unit {
                out.push(' ');
                out.push_str(&u.name);
            }
            if let Some(f) = fit {
                out.push(' ');
                out.push_str(f);
            }
            out
        }
        ExprKind::Text(text) => quote_str(text),
        ExprKind::Flag(flag) => {
            if *flag {
                "true".to_owned()
            } else {
                "false".to_owned()
            }
        }
        ExprKind::None => "none".to_owned(),
        ExprKind::Path(path) => path.text(),
        ExprKind::List(items) => {
            let body: Vec<String> = items.iter().map(render_expr).collect();
            format!("[{}]", body.join(", "))
        }
        ExprKind::Record { of, fields } => {
            let body: Vec<String> = fields.iter().map(render_field_plain).collect();
            match of {
                Some(name) => format!("{} {{ {} }}", name.text, body.join(", ")),
                None => format!("{{ {} }}", body.join(", ")),
            }
        }
        ExprKind::Spread { of, items } => {
            let body: Vec<String> = items
                .iter()
                .map(|it| match it {
                    RecordItem::Spread(e) => format!("..{}", render_expr(e)),
                    RecordItem::Field(f) => render_field_plain(f),
                })
                .collect();
            match of {
                Some(name) => format!("{} {{ {} }}", name.text, body.join(", ")),
                None => format!("{{ {} }}", body.join(", ")),
            }
        }
        ExprKind::Call { name, args } => {
            let body: Vec<String> = args.iter().map(render_expr).collect();
            format!("{}({})", name.text, body.join(", "))
        }
        ExprKind::Negate(inner) => format!("-({})", render_expr(inner)),
        ExprKind::Not(inner) => format!("not ({})", render_expr(inner)),
        ExprKind::Binary(op, left, right) => {
            format!(
                "({} {} {})",
                render_expr(left),
                op.text(),
                render_expr(right)
            )
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            if *symmetric {
                format!("{} +- {}", render_expr(nominal), render_expr(upper))
            } else {
                format!(
                    "{} +{} / {}",
                    render_expr(nominal),
                    render_expr(upper),
                    render_expr(lower)
                )
            }
        }
        ExprKind::Convert { value, unit } => format!("{} as {}", render_expr(value), unit.name),
        ExprKind::Comp { body, clauses } => render_comp(body, clauses),
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => {
            let sep = if *inclusive { "..=" } else { ".." };
            let s = start.as_deref().map(render_expr).unwrap_or_default();
            let e = end.as_deref().map(render_expr).unwrap_or_default();
            format!("{s}{sep}{e}")
        }
        ExprKind::In { value, target } => {
            format!("{} in {}", render_expr(value), render_expr(target))
        }
        ExprKind::Match { value, arms } => render_match(value, arms),
        ExprKind::Coalesce(left, right) => {
            format!("{} ?? {}", render_expr(left), render_expr(right))
        }
        ExprKind::HolePick { domain } => format!("? in {}", render_expr(domain)),
        ExprKind::Approx {
            left,
            right,
            tol,
            relative,
        } => {
            let suffix = if *relative { "%" } else { "" };
            format!(
                "{} ~= {} within {}{suffix}",
                render_expr(left),
                render_expr(right),
                render_expr(tol)
            )
        }
        ExprKind::With { scope, body } => {
            format!("with {} {{ {} }}", render_expr(scope), render_expr(body))
        }
        ExprKind::Anchor(path) => format!("@{}", path.text()),
        ExprKind::Where { body, bindings } => {
            let pairs: Vec<String> = bindings
                .iter()
                .map(|field| format!("{} = {}", field.name.text, render_expr(&field.value)))
                .collect();
            format!("{} where {}", render_expr(body), pairs.join(", "))
        }
        ExprKind::Hole => "?".to_owned(),
    }
}

fn render_comp(body: &Expr, clauses: &[CompClause]) -> String {
    let mut out = String::from("[");
    out.push_str(&render_expr(body));
    for clause in clauses {
        out.push_str(" for ");
        out.push_str(&clause.name.text);
        out.push_str(" in ");
        out.push_str(&render_expr(&clause.iter));
        for guard in &clause.guards {
            out.push_str(" if ");
            out.push_str(&render_expr(guard));
        }
    }
    out.push(']');
    out
}

fn render_match(value: &Expr, arms: &[MatchArm]) -> String {
    let mut out = String::from("match ");
    out.push_str(&render_expr(value));
    out.push_str(" { ");
    let rendered: Vec<String> = arms
        .iter()
        .map(|arm| {
            let pats: Vec<String> = arm.patterns.iter().map(render_pattern).collect();
            format!("{} => {}", pats.join(" | "), render_expr(&arm.body))
        })
        .collect();
    out.push_str(&rendered.join(", "));
    out.push_str(" }");
    out
}

fn render_pattern(pat: &Pattern) -> String {
    match pat {
        Pattern::Wild => "_".to_owned(),
        Pattern::Value(expr) => render_expr(expr),
        Pattern::Range {
            start,
            end,
            inclusive,
        } => {
            let sep = if *inclusive { "..=" } else { ".." };
            let s = start.as_ref().map(render_expr).unwrap_or_default();
            let e = end.as_ref().map(render_expr).unwrap_or_default();
            format!("{s}{sep}{e}")
        }
    }
}

fn quote_str(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}
