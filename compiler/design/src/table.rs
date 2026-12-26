use std::collections::HashSet;

use arc_syntax::{Expr, ExprKind, File, Member, Unit, unit};

use crate::share::share;
use crate::value::{Quantity, Value, Wrong};

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub source: Option<String>,
    pub rows: Vec<Value>,
}

struct Column {
    name: String,
    unit: Option<Unit>,
    words: bool,
}

fn clean_name(asked: &str) -> Result<String, Wrong> {
    let trimmed = asked.trim();
    if trimmed.is_empty() {
        return Err(Wrong::new(
            "table name is empty",
            "write table(\"name.tsv\")",
        ));
    }
    let normalized = trimmed.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') {
        return Err(Wrong::new(
            format!("table path `{asked}` must be relative"),
            "put the file under tables/ or std/tables/",
        ));
    }
    let mut parts = Vec::new();
    for segment in normalized.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                return Err(Wrong::new(
                    format!("table path `{asked}` may not contain `..`"),
                    "use a name inside tables/ or std/tables/",
                ));
            }
            part => parts.push(part),
        }
    }
    if parts.is_empty() {
        return Err(Wrong::new(
            format!("table path `{asked}` is empty"),
            "write table(\"name.tsv\")",
        ));
    }
    Ok(parts.join("/"))
}

pub(crate) fn candidates(
    file_path: &str,
    asked: &str,
) -> Result<(Vec<String>, Vec<String>), Wrong> {
    let clean = clean_name(asked)?;
    if let Some(rest) = clean.strip_prefix("std/tables/") {
        return Ok((Vec::new(), vec![format!("tables/{rest}")]));
    }
    let bundled_key = if let Some(rest) = clean.strip_prefix("tables/") {
        format!("tables/{rest}")
    } else {
        format!("tables/{clean}")
    };
    let mut local = Vec::new();
    let in_std = file_path.starts_with("std/");
    if !in_std {
        let folder = file_path
            .rfind('/')
            .and_then(|at| file_path.get(..=at))
            .unwrap_or("");
        if clean.starts_with("tables/") {
            if !folder.is_empty() {
                local.push(format!("{folder}{clean}"));
            }
            local.push(clean);
        } else {
            if !folder.is_empty() {
                local.push(format!("{folder}tables/{clean}"));
            }
            local.push(format!("tables/{clean}"));
        }
    }
    Ok((local, vec![bundled_key]))
}

#[must_use]
pub fn bundled_table(asked: &str) -> Option<&'static str> {
    let clean = clean_name(asked).ok()?;
    let key = if let Some(rest) = clean.strip_prefix("std/tables/") {
        format!("tables/{rest}")
    } else if clean.starts_with("tables/") {
        clean
    } else {
        format!("tables/{clean}")
    };
    share()
        .tables
        .iter()
        .find(|(known, _)| *known == key)
        .map(|(_, text)| *text)
}

fn parse_decimal(cell: &str) -> Option<f64> {
    if cell.is_empty() {
        return None;
    }
    let bytes = cell.as_bytes();
    let mut comma_at = None;
    let mut has_dot = false;
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'.' {
            has_dot = true;
            break;
        }
        if b == b',' {
            if comma_at.is_some() {
                return None;
            }
            comma_at = Some(idx);
        }
    }
    let value = if !has_dot && let Some(pos) = comma_at {
        if bytes.len() <= 64 {
            let mut buf = [0u8; 64];
            if let Some(dst) = buf.get_mut(..bytes.len()) {
                dst.copy_from_slice(bytes);
                if let Some(slot) = dst.get_mut(pos) {
                    *slot = b'.';
                }
                std::str::from_utf8(dst).ok()?.parse::<f64>().ok()?
            } else {
                cell.replace(',', ".").parse::<f64>().ok()?
            }
        } else {
            cell.replace(',', ".").parse::<f64>().ok()?
        }
    } else {
        cell.parse::<f64>().ok()?
    };
    value.is_finite().then_some(value)
}

fn parse_header<'a>(path: &str, line_no: usize, raw: &'a str) -> Result<Vec<Column>, Wrong> {
    let mut columns = Vec::new();
    let mut seen: HashSet<&'a str> = HashSet::new();
    for (index, item) in raw.split('\t').enumerate() {
        let col = item.trim();
        let col_no = index + 1;
        if col.is_empty() {
            return Err(Wrong::new(
                format!("{path}:{line_no}: column {col_no} has an empty header"),
                "name every column in the header row",
            ));
        }
        let (name, unit_text) = if let Some((name, rest)) = col.split_once('[') {
            let Some(unit_str) = rest.strip_suffix(']') else {
                return Err(Wrong::new(
                    format!("{path}:{line_no}: column `{col}` has an unclosed `[`"),
                    "write headers as `name[unit]`, such as `torque[Nm]`",
                ));
            };
            let name = name.trim();
            let unit_str = unit_str.trim();
            if name.is_empty() || unit_str.is_empty() {
                return Err(Wrong::new(
                    format!("{path}:{line_no}: column `{col}` needs both a name and a unit"),
                    "write headers as `name[unit]`, such as `torque[Nm]`",
                ));
            }
            (name, Some(unit_str))
        } else if col.contains(']') {
            return Err(Wrong::new(
                format!("{path}:{line_no}: column `{col}` has an unmatched `]`"),
                "write headers as `name[unit]`, such as `torque[Nm]`",
            ));
        } else {
            (col, None)
        };
        if !seen.insert(name) {
            return Err(Wrong::new(
                format!("{path}:{line_no}: duplicate column `{name}`"),
                "give every column a distinct name",
            ));
        }
        let parsed_unit = match unit_text {
            Some(text) => Some(unit(text).ok_or_else(|| {
                Wrong::new(
                    format!("{path}:{line_no}: unknown unit `{text}` in column `{name}`"),
                    "use an arc unit such as mm, Nm, rpm, deg, kN or MPa",
                )
            })?),
            None => None,
        };
        columns.push(Column {
            name: name.to_owned(),
            unit: parsed_unit,
            words: false,
        });
    }
    Ok(columns)
}

fn parse_cell(path: &str, line_no: usize, column: &Column, raw: &str) -> Result<Value, Wrong> {
    let cell = raw.trim();
    if let Some(parsed_unit) = &column.unit {
        let value = parse_decimal(cell).ok_or_else(|| {
            Wrong::new(
                format!(
                    "{path}:{line_no}: column `{}` expects a number in `[{}]`, got `{cell}`",
                    column.name, parsed_unit.name
                ),
                "write a finite number using a dot or decimal comma",
            )
        })?;
        return Ok(Value::Number(Quantity {
            base: parsed_unit.to_base(value),
            dims: parsed_unit.dims,
            unit: Some(parsed_unit.name.clone()),
            fit: None,
            worked: false,
        }));
    }
    if !column.words
        && let Some(value) = parse_decimal(cell)
    {
        return Ok(Value::Number(Quantity {
            base: value,
            dims: [0; 5],
            unit: None,
            fit: None,
            worked: false,
        }));
    }
    match cell {
        "true" => Ok(Value::Flag(true)),
        "false" => Ok(Value::Flag(false)),
        _ => Ok(Value::Text(cell.to_owned())),
    }
}

fn mark_words(columns: &mut [Column], cells: &[(usize, Vec<&str>)]) {
    for (at, column) in columns.iter_mut().enumerate() {
        column.words = cells.iter().filter_map(|(_, row)| row.get(at)).any(|cell| {
            !matches!(cell.trim(), "true" | "false") && parse_decimal(cell.trim()).is_none()
        });
    }
}

pub(crate) fn parse_table_raw(path: &str, text: &str) -> Result<Table, Wrong> {
    let mut sources = Vec::new();
    let mut columns: Option<Vec<Column>> = None;
    let mut cells: Vec<(usize, Vec<&str>)> = Vec::new();
    for (index, raw_line) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim_start_matches([' ', '\t']);
        if trimmed.is_empty() {
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix('#') {
            let body = comment.trim();
            if let Some((key, value)) = body.split_once(':')
                && key.trim().eq_ignore_ascii_case("source")
            {
                let value = value.trim();
                if !value.is_empty() {
                    sources.push(value.to_owned());
                }
            }
            continue;
        }
        let Some(headers) = columns.as_ref() else {
            columns = Some(parse_header(path, line_no, line)?);
            continue;
        };
        let found: Vec<&str> = line.split('\t').collect();
        if found.len() != headers.len() {
            return Err(Wrong::new(
                format!(
                    "{path}:{line_no}: expected {} columns, got {}",
                    headers.len(),
                    found.len(),
                ),
                "match the tab-separated column count of the header row",
            ));
        }
        cells.push((line_no, found));
    }
    let Some(mut columns) = columns else {
        return Err(Wrong::new(
            format!("{path}: table has no header row"),
            "add a tab-separated header line such as `torque[Nm]\\td_max[mm]`",
        ));
    };
    mark_words(&mut columns, &cells);
    let mut rows = Vec::with_capacity(cells.len());
    for (line_no, row) in &cells {
        let mut fields = Vec::with_capacity(row.len());
        for (column, cell) in columns.iter().zip(row) {
            fields.push((
                column.name.clone(),
                parse_cell(path, *line_no, column, cell)?,
            ));
        }
        rows.push(Value::Record(fields));
    }
    let source = (!sources.is_empty()).then(|| sources.join("; "));
    Ok(Table { source, rows })
}

pub fn parse_table(path: &str, text: &str) -> Result<Table, String> {
    parse_table_raw(path, text).map_err(|wrong| format!("{}; {}", wrong.message, wrong.fix))
}

fn collect_expr_tables(expr: &Expr, out: &mut Vec<String>) {
    match &expr.kind {
        ExprKind::Call { name, args } => {
            if matches!(name.text.as_str(), "table" | "table_source")
                && let Some(arg) = args.first()
                && let ExprKind::Text(path) = &arg.kind
            {
                out.push(path.clone());
            }
            for arg in args {
                collect_expr_tables(arg, out);
            }
        }
        ExprKind::List(items) => {
            for item in items {
                collect_expr_tables(item, out);
            }
        }
        ExprKind::Record { fields, .. } => {
            for field in fields {
                collect_expr_tables(&field.value, out);
            }
        }
        ExprKind::Spread { items, .. } => {
            for item in items {
                match item {
                    arc_syntax::RecordItem::Spread(value) => collect_expr_tables(value, out),
                    arc_syntax::RecordItem::Field(field) => {
                        collect_expr_tables(&field.value, out);
                    }
                }
            }
        }
        ExprKind::Negate(inner) | ExprKind::Not(inner) => collect_expr_tables(inner, out),
        ExprKind::Binary(_, left, right) | ExprKind::Coalesce(left, right) => {
            collect_expr_tables(left, out);
            collect_expr_tables(right, out);
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            ..
        } => {
            collect_expr_tables(nominal, out);
            collect_expr_tables(upper, out);
            collect_expr_tables(lower, out);
        }
        ExprKind::Convert { value, .. } => collect_expr_tables(value, out),
        ExprKind::Comp { body, clauses } => {
            collect_expr_tables(body, out);
            for clause in clauses {
                collect_expr_tables(&clause.iter, out);
                for guard in &clause.guards {
                    collect_expr_tables(guard, out);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(expr) = start {
                collect_expr_tables(expr, out);
            }
            if let Some(expr) = end {
                collect_expr_tables(expr, out);
            }
        }
        ExprKind::In { value, target } => {
            collect_expr_tables(value, out);
            collect_expr_tables(target, out);
        }
        ExprKind::Match { value, arms } => {
            collect_expr_tables(value, out);
            for arm in arms {
                for pat in &arm.patterns {
                    match pat {
                        arc_syntax::Pattern::Wild => {}
                        arc_syntax::Pattern::Value(expr) => collect_expr_tables(expr, out),
                        arc_syntax::Pattern::Range { start, end, .. } => {
                            if let Some(expr) = start {
                                collect_expr_tables(expr, out);
                            }
                            if let Some(expr) = end {
                                collect_expr_tables(expr, out);
                            }
                        }
                    }
                }
                collect_expr_tables(&arm.body, out);
            }
        }
        ExprKind::HolePick { domain } => collect_expr_tables(domain, out),
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            collect_expr_tables(left, out);
            collect_expr_tables(right, out);
            collect_expr_tables(tol, out);
        }
        ExprKind::With { scope, body } => {
            collect_expr_tables(scope, out);
            collect_expr_tables(body, out);
        }
        ExprKind::Where { body, bindings } => {
            collect_expr_tables(body, out);
            for field in bindings {
                collect_expr_tables(&field.value, out);
            }
        }
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Path(_)
        | ExprKind::Anchor(_)
        | ExprKind::Hole => {}
    }
}

fn collect_member_tables(member: &Member, out: &mut Vec<String>) {
    match member {
        Member::In(input) => {
            if let Some(value) = &input.value {
                collect_expr_tables(value, out);
            }
        }
        Member::Let(field) | Member::Seal(field) | Member::Set(field) => {
            collect_expr_tables(&field.value, out);
        }
        Member::Check { test, .. } => {
            collect_expr_tables(test, out);
        }
        Member::Join(join) => {
            for field in &join.fields {
                collect_expr_tables(&field.value, out);
            }
        }
        Member::When { cond, members, .. } => {
            collect_expr_tables(cond, out);
            for inner in members {
                collect_member_tables(inner, out);
            }
        }
    }
}

pub(crate) fn referenced_tables(file: &File) -> Vec<String> {
    let mut out = Vec::new();
    for constant in &file.consts {
        collect_expr_tables(&constant.field.value, &mut out);
    }
    for part in &file.parts {
        for member in &part.members {
            collect_member_tables(member, &mut out);
        }
    }
    out
}

pub(crate) fn resolve_text(
    asked: &str,
    text: Option<(&str, &str)>,
) -> Result<(String, String), Wrong> {
    if let Some((path, body)) = text {
        return Ok((path.to_owned(), body.to_owned()));
    }
    let clean = clean_name(asked)?;
    if let Some(body) = bundled_table(&clean) {
        return Ok((
            format!(
                "std/tables/{}",
                clean
                    .strip_prefix("std/tables/")
                    .unwrap_or_else(|| clean.strip_prefix("tables/").unwrap_or(&clean))
            ),
            body.to_owned(),
        ));
    }
    Err(Wrong::new(
        format!("there is no table `{asked}`"),
        "put it under tables/ in the project or std/tables/ in the library",
    ))
}

#[cfg(test)]
#[path = "table.test.rs"]
mod tests;
