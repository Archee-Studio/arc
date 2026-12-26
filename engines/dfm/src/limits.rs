use std::collections::BTreeMap;
use std::sync::LazyLock;

use crate::error::AnalyzeError;

const SOURCE_COLUMNS: [&str; 5] = ["source", "edition", "clause", "row", "access"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Public,
    Secondary,
    Pending,
}

impl Access {
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "public" => Some(Self::Public),
            "secondary" => Some(Self::Secondary),
            "pending" => Some(Self::Pending),
            _ => None,
        }
    }

    fn rank(self) -> u8 {
        match self {
            Self::Public => 0,
            Self::Secondary => 1,
            Self::Pending => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Citation {
    pub table: String,
    pub source: String,
    pub edition: String,
    pub clause: String,
    pub row: String,
    pub access: Access,
}

impl Citation {
    fn rank(&self) -> u8 {
        self.access.rank()
    }
}

#[derive(Clone, Debug)]
pub struct LimitRow {
    cells: BTreeMap<String, String>,
    pub cite: Citation,
}

impl LimitRow {
    #[must_use]
    pub fn cell(&self, column: &str) -> &str {
        self.cells.get(column).map_or("", String::as_str)
    }
}

#[derive(Clone, Debug)]
pub enum Limit {
    Value { value: f64, cite: Citation },
    Missing { table: String, detail: String },
    Pending { cite: Citation, detail: String },
}

#[derive(Clone, Debug)]
pub struct LimitTable {
    pub name: String,
    values: Vec<String>,
    rows: Vec<LimitRow>,
}

fn split(text: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.as_str().starts_with('"') => {
                chars.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => cells.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    cells.push(cell);
    cells.into_iter().map(|c| c.trim().to_owned()).collect()
}

impl LimitTable {
    pub fn load(name: &str, text: &str) -> Result<Self, AnalyzeError> {
        let fail = |detail: String| AnalyzeError::Limit {
            table: name.to_owned(),
            detail,
        };
        let mut lines = text.lines().filter(|line| !line.trim().is_empty());
        let header = lines.next().ok_or_else(|| fail("no header".to_owned()))?;
        let columns = split(header);
        for source in SOURCE_COLUMNS {
            if !columns.iter().any(|column| column == source) {
                return Err(fail(format!("no `{source}` column")));
            }
        }
        let source_at = columns
            .iter()
            .position(|c| c == SOURCE_COLUMNS[0])
            .unwrap_or(columns.len());
        let values: Vec<String> = columns
            .iter()
            .take(source_at)
            .filter(|c| !c.ends_with('*'))
            .map(|c| c.trim_end_matches('*').to_owned())
            .collect();
        let mut rows = Vec::new();
        for (index, line) in lines.enumerate() {
            let cells = split(line);
            if cells.len() != columns.len() {
                return Err(fail(format!(
                    "row {} has {} cells, expected {}",
                    index + 2,
                    cells.len(),
                    columns.len()
                )));
            }
            let mut by_name = BTreeMap::new();
            for (column, cell) in columns.iter().zip(&cells) {
                by_name.insert(column.trim_end_matches('*').to_owned(), cell.clone());
            }
            let field = |column: &str| by_name.get(column).cloned().unwrap_or_default();
            let access_text = field("access");
            let access = Access::from_name(&access_text)
                .ok_or_else(|| fail(format!("unknown access `{access_text}`")))?;
            for value in &values {
                let cell = field(value);
                if !cell.is_empty() && !cell.parse::<f64>().is_ok_and(f64::is_finite) {
                    return Err(fail(format!("`{value}` is not a finite number: `{cell}`")));
                }
            }
            rows.push(LimitRow {
                cite: Citation {
                    table: name.to_owned(),
                    source: field("source"),
                    edition: field("edition"),
                    clause: field("clause"),
                    row: field("row"),
                    access,
                },
                cells: by_name,
            });
        }
        Ok(Self {
            name: name.to_owned(),
            values,
            rows,
        })
    }

    #[must_use]
    pub fn limit(&self, column: &str, matches: &[(&str, &str)]) -> Limit {
        if !self.values.iter().any(|value| value == column) {
            return Limit::Missing {
                table: self.name.clone(),
                detail: format!("no `{column}` column"),
            };
        }
        let found = self
            .rows
            .iter()
            .filter(|row| {
                matches.iter().all(|(key, wanted)| {
                    let cell = row.cell(key);
                    cell == *wanted || cell == "all"
                })
            })
            .min_by_key(|row| {
                let wildcards = matches
                    .iter()
                    .filter(|(key, wanted)| row.cell(key) != *wanted)
                    .count();
                (row.cite.rank(), wildcards)
            });
        let Some(row) = found else {
            let detail = matches
                .iter()
                .map(|(key, wanted)| format!("{key}={wanted}"))
                .collect::<Vec<_>>()
                .join(" ");
            return Limit::Missing {
                table: self.name.clone(),
                detail,
            };
        };
        let cell = row.cell(column);
        if cell.is_empty() {
            return Limit::Pending {
                cite: row.cite.clone(),
                detail: format!("{} {} is not on file", row.cite.row, column),
            };
        }
        match cell.parse::<f64>() {
            Ok(value) => Limit::Value {
                value,
                cite: row.cite.clone(),
            },
            Err(_) => Limit::Pending {
                cite: row.cite.clone(),
                detail: format!("{} {column} is not a number", row.cite.row),
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct Limits {
    pub wall: LimitTable,
    pub draft: LimitTable,
    pub undercut: LimitTable,
    pub bend: LimitTable,
}

impl Limits {
    pub fn load() -> Result<Self, AnalyzeError> {
        Ok(Self {
            wall: LimitTable::load("min_wall", include_str!("../limits/min_wall.csv"))?,
            draft: LimitTable::load("draft", include_str!("../limits/draft.csv"))?,
            undercut: LimitTable::load("undercut", include_str!("../limits/undercut.csv"))?,
            bend: LimitTable::load("sheet_bend", include_str!("../tables/sheet_bend.csv"))?,
        })
    }
}

static SHIPPED: LazyLock<Result<Limits, String>> =
    LazyLock::new(|| Limits::load().map_err(|error| error.to_string()));

impl Limits {
    pub fn shipped() -> Result<&'static Self, AnalyzeError> {
        match &*SHIPPED {
            Ok(limits) => Ok(limits),
            Err(detail) => Err(AnalyzeError::Limit {
                table: "shipped".to_owned(),
                detail: detail.clone(),
            }),
        }
    }
}
