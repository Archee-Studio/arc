use crate::emit::error::EmitError;
use crate::emit::format::normalize_zero;

#[derive(Clone, Debug, PartialEq)]
pub struct CalculationBook {
    pub title: String,
    pub document_id: String,
    pub revision: String,
    pub standard_profile: String,
    pub author_org: String,
    pub decimal_comma: bool,
    pub chapters: Vec<CalcChapter>,
    pub scope_disclosures: Vec<String>,
    pub bom_rows: Vec<DossierBomRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CalcChapter {
    pub heading: String,
    pub summary: String,
    pub equations: Vec<CalcEquation>,
    pub tables: Vec<CalcTable>,
    pub checks: Vec<CalcCheck>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalcEquation {
    pub name: String,
    pub latex_expr: String,
    pub typst_expr: String,
    pub value_display: String,
    pub unit: String,
    pub norm_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CalcCheck {
    pub id: String,
    pub description: String,
    pub actual_display: String,
    pub limit_display: String,
    pub margin_pct: f64,
    pub pass: bool,
    pub norm_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalcTable {
    pub caption: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DossierBomRow {
    pub item_no: u32,
    pub code: String,
    pub name: String,
    pub qty: u32,
    pub material: String,
    pub mass_kg: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SafetyMarginRow {
    pub mode: String,
    pub demand: f64,
    pub capacity: f64,
    pub sf: f64,
    pub required_sf: f64,
    pub status: String,
    pub norm: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BeamStationRow {
    pub label: String,
    pub x_mm: f64,
    pub mx_nm: f64,
    pub my_nm: f64,
    pub torque_nm: f64,
    pub m_td_nm: f64,
    pub d_min_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopOpRow {
    pub op_code: String,
    pub stage: String,
    pub workcenter: String,
    pub spec: String,
    pub hold_point: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DossierLedger {
    pub safety_margins: Vec<SafetyMarginRow>,
    pub beam_stations: Vec<BeamStationRow>,
    pub shop_ops: Vec<ShopOpRow>,
}

impl DossierLedger {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.safety_margins.is_empty() && self.beam_stations.is_empty() && self.shop_ops.is_empty()
    }
}

pub fn validate_dossier_ledger(ledger: &DossierLedger) -> Result<(), EmitError> {
    for row in &ledger.safety_margins {
        if !row.demand.is_finite()
            || !row.capacity.is_finite()
            || !row.sf.is_finite()
            || !row.required_sf.is_finite()
        {
            return Err(EmitError::NonFiniteDossierValue(row.mode.clone()));
        }
    }
    for row in &ledger.beam_stations {
        if !row.x_mm.is_finite()
            || !row.mx_nm.is_finite()
            || !row.my_nm.is_finite()
            || !row.torque_nm.is_finite()
            || !row.m_td_nm.is_finite()
            || !row.d_min_mm.is_finite()
        {
            return Err(EmitError::NonFiniteDossierValue(row.label.clone()));
        }
    }
    Ok(())
}

impl CalculationBook {
    #[must_use]
    pub fn check_counts(&self) -> (usize, usize) {
        let mut passed = 0_usize;
        let mut total = 0_usize;
        for chapter in &self.chapters {
            for check in &chapter.checks {
                total = total.saturating_add(1);
                if check.pass {
                    passed = passed.saturating_add(1);
                }
            }
        }
        (passed, total)
    }

    #[must_use]
    pub fn total_bom_mass_kg(&self) -> f64 {
        let mut total = 0.0_f64;
        for row in &self.bom_rows {
            total += normalize_zero(row.mass_kg) * f64::from(row.qty);
        }
        normalize_zero(total)
    }
}

pub fn validate_calculation_book(book: &CalculationBook) -> Result<(), EmitError> {
    if book.title.trim().is_empty() {
        return Err(EmitError::EmptyDossierTitle);
    }
    for chapter in &book.chapters {
        for check in &chapter.checks {
            if !check.margin_pct.is_finite() {
                return Err(EmitError::NonFiniteDossierValue(check.id.clone()));
            }
        }
    }
    for row in &book.bom_rows {
        if !row.mass_kg.is_finite() {
            return Err(EmitError::NonFiniteDossierValue(row.code.clone()));
        }
    }
    Ok(())
}

#[must_use]
pub fn format_decimal(value: f64, places: usize, decimal_comma: bool) -> String {
    let v = normalize_zero(value);
    let formatted = format!("{v:.places$}");
    let normalized = match formatted.strip_prefix('-') {
        Some(rest) if rest.bytes().all(|b| b == b'0' || b == b'.') => rest,
        _ => formatted.as_str(),
    };
    if decimal_comma {
        normalized.replace('.', ",")
    } else {
        normalized.to_owned()
    }
}

#[must_use]
pub fn format_decimal_str(raw: &str, decimal_comma: bool) -> String {
    if !decimal_comma {
        return raw.to_owned();
    }
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    for (idx, ch) in chars.iter().enumerate() {
        if *ch == '.' {
            let prev_digit = idx
                .checked_sub(1)
                .and_then(|i| chars.get(i))
                .is_some_and(char::is_ascii_digit);
            let next_digit = chars
                .get(idx.saturating_add(1))
                .is_some_and(char::is_ascii_digit);
            if prev_digit && next_digit {
                out.push(',');
                continue;
            }
        }
        out.push(*ch);
    }
    out
}

#[must_use]
pub fn escape_typst(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut at_item_start = true;
    while let Some(ch) = chars.next() {
        let next_is_ws = chars.peek().is_some_and(|c| c.is_whitespace());
        match ch {
            '\\' => out.push_str("\\\\"),
            '#' => out.push_str("\\#"),
            '$' => out.push_str("\\$"),
            '%' => out.push_str("\\%"),
            '_' => out.push_str("\\_"),
            '&' => out.push_str("\\&"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '*' => out.push_str("\\*"),
            '[' => out.push_str("\\["),
            ']' => out.push_str("\\]"),
            '<' => out.push_str("\\<"),
            '>' => out.push_str("\\>"),
            '@' => out.push_str("\\@"),
            '`' => out.push_str("\\`"),
            '~' => out.push_str("\\~"),
            '"' => out.push_str("\\\""),
            '\'' => out.push_str("\\'"),
            '/' => out.push_str("\\/"),
            '=' => out.push_str("\\="),
            '-' if at_item_start && next_is_ws => out.push_str("\\-"),
            '+' if at_item_start && next_is_ws => out.push_str("\\+"),
            '\n' | '\t' => out.push(' '),
            '\r' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
        at_item_start = ch.is_whitespace();
    }
    out
}

#[must_use]
pub fn escape_typst_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\t' => out.push(' '),
            '\r' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[must_use]
pub fn escape_latex(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\textbackslash{}"),
            '#' => out.push_str("\\#"),
            '$' => out.push_str("\\$"),
            '%' => out.push_str("\\%"),
            '_' => out.push_str("\\_"),
            '&' => out.push_str("\\&"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            '*' => out.push_str("\\textasteriskcentered{}"),
            '<' => out.push_str("\\textless{}"),
            '>' => out.push_str("\\textgreater{}"),
            '[' => out.push_str("{[}"),
            ']' => out.push_str("{]}"),
            '\n' | '\t' => out.push(' '),
            '\r' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[must_use]
pub fn sanitize_typst_math(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut backslashes = 0_usize;
    while let Some(ch) = chars.next() {
        if backslashes.is_multiple_of(2) && ch == '/' && chars.peek() == Some(&'/') {
            for next in chars.by_ref() {
                if next == '\n' {
                    out.push(' ');
                    break;
                }
            }
            backslashes = 0;
            continue;
        }
        match ch {
            '\\' => {
                out.push('\\');
                backslashes = backslashes.saturating_add(1);
                continue;
            }
            '$' => {
                if backslashes.is_multiple_of(2) {
                    out.push_str("\\$");
                } else {
                    out.push('$');
                }
            }
            '\n' | '\t' => out.push(' '),
            '\r' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
        backslashes = 0;
    }
    out
}

#[must_use]
pub fn sanitize_latex_math(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    let mut backslashes = 0_usize;
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                out.push('\\');
                backslashes = backslashes.saturating_add(1);
                continue;
            }
            '%' if backslashes.is_multiple_of(2) => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        out.push(' ');
                        break;
                    }
                }
            }
            '\n' | '\t' => out.push(' '),
            '\r' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
        backslashes = 0;
    }
    out
}
