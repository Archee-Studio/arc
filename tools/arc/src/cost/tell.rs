use super::Cost;
use super::Line;
use super::Money;
use super::Verdict;
use super::index::{push_fmt, push_part};

fn push_joined<S: AsRef<str>>(out: &mut String, items: &[S]) {
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(item.as_ref());
    }
}

fn line(one: &Line, machines: u32, out: &mut String) {
    push_fmt(out, format_args!("{} x {}", one.count, one.name));
    if let Some(stock) = &one.stock {
        let material = one.material.as_deref().unwrap_or("no material");
        push_part(out, format_args!("    from {material} {}", stock.size));
        if let Some((whole, cut)) = stock.kg.zip(stock.cut_kg) {
            push_part(out, format_args!(", {whole:.2} kg, {cut:.2} kg cut away"));
        }
        out.push('\n');
    }
    if one.stock.as_ref().is_some_and(|stock| stock.mostly_cut) {
        push_fmt(
            out,
            format_args!(
                "    most of this stock is cut away; if it is cast, welded or a tube, give `each` of \"{}\"",
                one.name
            ),
        );
    }
    if let Some(base) = one.base {
        let what = match (one.quoted, one.bought) {
            (true, false) => "quoted, with any heat or finish",
            (true, true) => "bought",
            (false, _) => "stock and machining",
        };
        push_fmt(out, format_args!("    {base} each, {what}"));
    }
    for extra in &one.extras {
        out.push_str("    ");
        match extra.each {
            Some(each) => push_part(out, format_args!("{each} each")),
            None => out.push_str("no price"),
        }
        push_fmt(out, format_args!(", {}: {}", extra.what, extra.of));
    }
    if one.amount != Money::default() {
        let unit = one.unit();
        push_part(out, format_args!("    = {unit} x {}", one.count));
        if machines != 1 {
            push_part(out, format_args!(" x {machines} machines"));
        }
        push_fmt(out, format_args!(" = {}", one.amount));
    }
    if !one.needs.is_empty() {
        out.push_str("    no price: give ");
        push_joined(out, &one.needs);
        out.push('\n');
    }
}

fn sums(cost: &Cost, out: &mut String) {
    push_fmt(out, format_args!("parts {}", cost.parts));
    if let Some(fitting) = &cost.fitting {
        push_fmt(
            out,
            format_args!(
                "fitting {} ({} h a machine at {})",
                fitting.amount, fitting.hours, fitting.hour
            ),
        );
    }
    if let Some(transport) = cost.transport {
        push_fmt(out, format_args!("transport {transport}"));
    }
    if let Some(tax) = &cost.tax {
        push_fmt(
            out,
            format_args!("tax {} ({} % on the lines above)", tax.amount, tax.percent),
        );
    }
    let so_far = if cost.open == 0 { "" } else { " so far" };
    push_fmt(out, format_args!("total {}{so_far}", cost.known));
}

pub(super) fn tell(cost: &Cost) -> String {
    let cap = cost.lines.len().saturating_mul(160).saturating_add(256);
    let mut out = String::with_capacity(cap);
    push_part(&mut out, format_args!("cost of {}", cost.name));
    if cost.machines != 1 {
        push_part(&mut out, format_args!(", {} of them", cost.machines));
    }
    push_part(&mut out, format_args!(": {}", cost.known));
    let currency = cost.currency.trim_end();
    if !currency.is_empty() {
        out.push(' ');
        out.push_str(currency);
    }
    if cost.open != 0 {
        push_part(
            &mut out,
            format_args!(
                " so far, incomplete: {} of {} lines lack a price",
                cost.open,
                cost.lines.len()
            ),
        );
    }
    out.push('\n');
    if let Some((budget, verdict)) = cost.budget.zip(cost.verdict) {
        let gap = budget.gap(cost.known);
        match verdict {
            Verdict::Within => push_fmt(&mut out, format_args!("within the budget, {gap} left")),
            Verdict::Over => push_fmt(&mut out, format_args!("over the budget by {gap}")),
            Verdict::Unsure => push_fmt(
                &mut out,
                format_args!("{gap} of the budget is left for what has no price"),
            ),
        }
    }
    for one in &cost.lines {
        line(one, cost.machines, &mut out);
    }
    sums(cost, &mut out);
    out.push_str("an estimate from stock, metal cut away and the prices given");
    if !cost.not_in.is_empty() {
        out.push_str("; not in it: ");
        push_joined(&mut out, &cost.not_in);
        out.push_str(" (give `fitting`, `transport`, `tax_percent`)");
    }
    out.push('\n');
    out
}
