use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use thiserror::Error;

const SOURCE_COLUMNS: [&str; 5] = ["source", "edition", "clause", "row", "access"];
const NUMBER_TOLERANCE: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Public,
    Secondary,
    Pending,
}

impl Access {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "public" => Some(Self::Public),
            "secondary" => Some(Self::Secondary),
            "pending" => Some(Self::Pending),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Secondary => "secondary",
            Self::Pending => "pending",
        }
    }

    const fn rank(self) -> u8 {
        match self {
            Self::Public => 0,
            Self::Secondary => 1,
            Self::Pending => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRef {
    pub table: String,
    pub source: String,
    pub edition: String,
    pub clause: String,
    pub row: String,
    pub access: Access,
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum TableError {
    #[error("{table}:{line}: {reason}")]
    Malformed {
        table: String,
        line: usize,
        reason: String,
    },
    #[error("no Make table {name:?}")]
    MissingTable { name: String },
    #[error("table {table:?} has no row where {criteria}")]
    MissingRow { table: String, criteria: String },
    #[error("{table} row {row:?}: {column} is {state}")]
    EmptyCell {
        table: String,
        row: String,
        column: String,
        state: &'static str,
    },
    #[error("{table} has no column {column:?}")]
    MissingColumn { table: String, column: String },
    #[error("{table} row {row:?}: {column} is not a number ({value:?})")]
    InvalidNumber {
        table: String,
        row: String,
        column: String,
        value: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum CellMatch<'a> {
    Text(&'a str),
    Number(f64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRow {
    cells: Vec<(String, String)>,
    pub source: SourceRef,
}

impl TableRow {
    pub fn text(&self, column: &str) -> Result<&str, TableError> {
        for (name, value) in &self.cells {
            if name == column {
                if value.is_empty() {
                    let state = if self.source.access == Access::Pending {
                        "pending a licensed edition"
                    } else {
                        "empty"
                    };
                    return Err(TableError::EmptyCell {
                        table: self.source.table.clone(),
                        row: self.source.row.clone(),
                        column: column.to_owned(),
                        state,
                    });
                }
                return Ok(value.as_str());
            }
        }
        Err(TableError::MissingColumn {
            table: self.source.table.clone(),
            column: column.to_owned(),
        })
    }

    pub fn number(&self, column: &str) -> Result<f64, TableError> {
        let raw = self.text(column)?;
        raw.parse::<f64>()
            .map_err(|parse_err| TableError::InvalidNumber {
                table: self.source.table.clone(),
                row: self.source.row.clone(),
                column: column.to_owned(),
                value: format!("{raw} ({parse_err})"),
            })
    }

    fn matches(&self, column: &str, wanted: &CellMatch<'_>) -> bool {
        let Some((_, raw)) = self.cells.iter().find(|(name, _)| name == column) else {
            return false;
        };
        match wanted {
            CellMatch::Text(expected) => raw == expected,
            CellMatch::Number(expected) => raw
                .parse::<f64>()
                .is_ok_and(|parsed| (parsed - expected).abs() <= NUMBER_TOLERANCE),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub name: String,
    pub keys: Vec<String>,
    pub values: Vec<String>,
    pub rows: Vec<TableRow>,
}

impl Table {
    pub fn parse(name: &str, text: &str) -> Result<Self, TableError> {
        let cleaned = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut lines = cleaned.lines().enumerate();
        let Some((_, header_line)) = lines.next() else {
            return Err(TableError::Malformed {
                table: name.to_owned(),
                line: 1,
                reason: "empty table".to_owned(),
            });
        };
        let header = split_csv_line(header_line);
        if header.len() <= SOURCE_COLUMNS.len()
            || !header
                .get(header.len() - SOURCE_COLUMNS.len()..)
                .is_some_and(|tail| {
                    tail.iter()
                        .zip(SOURCE_COLUMNS)
                        .all(|(left, right)| left == right)
                })
        {
            return Err(TableError::Malformed {
                table: name.to_owned(),
                line: 1,
                reason: format!("header must end with {}", SOURCE_COLUMNS.join(",")),
            });
        }
        let data_len = header.len() - SOURCE_COLUMNS.len();
        let mut keys = Vec::new();
        let mut values = Vec::new();
        let mut columns = Vec::with_capacity(data_len);
        let mut saw_value = false;
        for col in header.iter().take(data_len) {
            if let Some(stripped) = col.strip_suffix('*') {
                if saw_value || stripped.is_empty() {
                    return Err(TableError::Malformed {
                        table: name.to_owned(),
                        line: 1,
                        reason: "key columns must be non-empty and precede value columns"
                            .to_owned(),
                    });
                }
                keys.push(stripped.to_owned());
                columns.push(stripped.to_owned());
            } else {
                if col.is_empty() {
                    return Err(TableError::Malformed {
                        table: name.to_owned(),
                        line: 1,
                        reason: "column names must be non-empty".to_owned(),
                    });
                }
                saw_value = true;
                values.push(col.clone());
                columns.push(col.clone());
            }
        }
        if keys.is_empty() {
            return Err(TableError::Malformed {
                table: name.to_owned(),
                line: 1,
                reason: "table must mark at least one key column with *".to_owned(),
            });
        }
        let width = header.len();
        let mut rows = Vec::new();
        for (idx, line) in lines {
            if line.trim().is_empty() {
                continue;
            }
            let cells = split_csv_line(line);
            if cells.len() != width {
                return Err(TableError::Malformed {
                    table: name.to_owned(),
                    line: idx + 2,
                    reason: format!("{} cells, header has {width}", cells.len()),
                });
            }
            let source_offset = data_len;
            let source = cells.get(source_offset).cloned().unwrap_or_default();
            let edition = cells.get(source_offset + 1).cloned().unwrap_or_default();
            let clause = cells.get(source_offset + 2).cloned().unwrap_or_default();
            let row = cells.get(source_offset + 3).cloned().unwrap_or_default();
            let access_str = cells.get(source_offset + 4).cloned().unwrap_or_default();
            let access = Access::parse(&access_str).ok_or_else(|| TableError::Malformed {
                table: name.to_owned(),
                line: idx + 2,
                reason: format!("unknown access {access_str:?}"),
            })?;
            let pairs = columns
                .iter()
                .zip(cells.iter().take(data_len))
                .map(|(col, val)| (col.clone(), val.clone()))
                .collect();
            rows.push(TableRow {
                cells: pairs,
                source: SourceRef {
                    table: name.to_owned(),
                    source,
                    edition,
                    clause,
                    row,
                    access,
                },
            });
        }
        Ok(Self {
            name: name.to_owned(),
            keys,
            values,
            rows,
        })
    }

    pub fn best(&self, criteria: &[(&str, CellMatch<'_>)]) -> Result<&TableRow, TableError> {
        for (column, _) in criteria {
            let known = self.keys.iter().any(|key| key == column)
                || self.values.iter().any(|val| val == column);
            if !known {
                return Err(TableError::MissingColumn {
                    table: self.name.clone(),
                    column: (*column).to_owned(),
                });
            }
        }
        let matching = self.rows.iter().filter(|row| {
            criteria
                .iter()
                .all(|(column, wanted)| row.matches(column, wanted))
        });
        preferred(matching, &self.name, || format_criteria(criteria))
    }

    pub fn labelled(&self, label: &str) -> Result<&TableRow, TableError> {
        let matching = self.rows.iter().filter(|row| row.source.row == label);
        preferred(matching, &self.name, || format!("row={label}"))
    }
}

fn preferred<'a>(
    rows: impl Iterator<Item = &'a TableRow>,
    table: &str,
    criteria: impl FnOnce() -> String,
) -> Result<&'a TableRow, TableError> {
    let mut chosen: Option<&'a TableRow> = None;
    for row in rows {
        match chosen {
            None => chosen = Some(row),
            Some(best) if row.source.access.rank() < best.source.access.rank() => {
                chosen = Some(row);
            }
            Some(_) => {}
        }
    }
    chosen.ok_or_else(|| TableError::MissingRow {
        table: table.to_owned(),
        criteria: criteria(),
    })
}

fn format_criteria(criteria: &[(&str, CellMatch<'_>)]) -> String {
    let mut out = String::new();
    for (index, (column, matched)) in criteria.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push_str(column);
        out.push('=');
        match matched {
            CellMatch::Text(text) => out.push_str(text),
            CellMatch::Number(value) => out.push_str(&value.to_string()),
        }
    }
    out
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' if quoted && chars.as_str().starts_with('"') => {
                chars.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => cells.push(std::mem::take(&mut cell).trim().to_owned()),
            other => cell.push(other),
        }
    }
    cells.push(cell.trim().to_owned());
    cells
}

#[derive(Clone, Debug, Default)]
pub struct Tables {
    by_name: BTreeMap<String, Table>,
}

impl Tables {
    pub fn insert(&mut self, table: Table) {
        self.by_name.insert(table.name.clone(), table);
    }

    pub fn table(&self, name: &str) -> Result<&Table, TableError> {
        self.by_name
            .get(name)
            .ok_or_else(|| TableError::MissingTable {
                name: name.to_owned(),
            })
    }

    pub fn load_shipped() -> Result<Self, TableError> {
        let embedded: [(&str, &str); 7] = [
            (
                "threads/metric_series",
                include_str!("../tables/threads/metric_series.csv"),
            ),
            (
                "threads/tap_drill",
                include_str!("../tables/threads/tap_drill.csv"),
            ),
            (
                "threads/tap_drill_form",
                include_str!("../tables/threads/tap_drill_form.csv"),
            ),
            (
                "threads/tap_lead",
                include_str!("../tables/threads/tap_lead.csv"),
            ),
            (
                "threads/tap_clearance",
                include_str!("../tables/threads/tap_clearance.csv"),
            ),
            (
                "threads/drill_point",
                include_str!("../tables/threads/drill_point.csv"),
            ),
            (
                "machining/edges",
                include_str!("../tables/machining/edges.csv"),
            ),
        ];
        let mut tables = Self::default();
        for (name, content) in embedded {
            tables.insert(Table::parse(name, content)?);
        }
        Ok(tables)
    }

    pub fn shipped() -> Result<&'static Self, TableError> {
        static SHIPPED: LazyLock<Result<Tables, TableError>> = LazyLock::new(Tables::load_shipped);
        match &*SHIPPED {
            Ok(tables) => Ok(tables),
            Err(error) => Err(error.clone()),
        }
    }
}
