use std::error::Error;
use std::fmt;
use std::str::FromStr;

use arc_design::{Fault, Node, Value};

use super::front::flattened;
use super::look::{HINT, told};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReportLayout {
    #[default]
    Technical,
    Brief,
    Compliance,
}

impl ReportLayout {
    pub const ALL: [Self; 3] = [Self::Technical, Self::Brief, Self::Compliance];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Technical => "technical",
            Self::Brief => "brief",
            Self::Compliance => "compliance",
        }
    }

    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Technical => "report",
            Self::Brief => "brief",
            Self::Compliance => "compliance",
        }
    }
}

impl fmt::Display for ReportLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutError {
    pub value: String,
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown report layout `{}` (expected one of: technical, brief, compliance)",
            self.value
        )
    }
}

impl Error for LayoutError {}

impl FromStr for ReportLayout {
    type Err = LayoutError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "technical" => Ok(Self::Technical),
            "brief" => Ok(Self::Brief),
            "compliance" => Ok(Self::Compliance),
            _ => Err(LayoutError {
                value: raw.trim().to_owned(),
            }),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReportMeta {
    pub layout: ReportLayout,
    pub organization: Option<String>,
    pub department: Option<String>,
    pub author: Option<String>,
    pub reviewer: Option<String>,
    pub document_id: Option<String>,
    pub revision: Option<String>,
    pub date: Option<String>,
}

fn non_empty(text: String) -> Option<String> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn dossier_opt(root: &Node, key: &str) -> Option<String> {
    non_empty(told(root, key))
}

fn title_opt(root: &Node, key: &str) -> Option<String> {
    let value = root.hint("cad", "title")?.field(key)?;
    non_empty(flattened(value))
}

impl ReportMeta {
    #[expect(clippy::missing_errors_doc, reason = "the fault says what is wrong")]
    pub fn from_root(root: &Node) -> Result<Self, Fault> {
        let layout = match root.hint(HINT, "layout") {
            None => ReportLayout::Technical,
            Some(Value::Text(raw)) => ReportLayout::from_str(raw).map_err(|err| Fault {
                path: root.path.clone(),
                message: err.to_string(),
                fix: "set `dossier.layout` to \"technical\", \"brief\", or \"compliance\""
                    .to_owned(),
            })?,
            Some(other) => {
                return Err(Fault {
                    path: root.path.clone(),
                    message: format!(
                        "unknown report layout `{other}` (expected one of: technical, brief, compliance)"
                    ),
                    fix: "set `dossier.layout` to \"technical\", \"brief\", or \"compliance\""
                        .to_owned(),
                });
            }
        };
        Ok(Self {
            layout,
            organization: dossier_opt(root, "organisation")
                .or_else(|| title_opt(root, "organisation")),
            department: dossier_opt(root, "department"),
            author: dossier_opt(root, "author").or_else(|| title_opt(root, "drawn")),
            reviewer: dossier_opt(root, "reviewer").or_else(|| title_opt(root, "checked")),
            document_id: dossier_opt(root, "document_id").or_else(|| title_opt(root, "number")),
            revision: dossier_opt(root, "revision"),
            date: dossier_opt(root, "date"),
        })
    }

    #[must_use]
    pub fn has_meta(&self) -> bool {
        self.organization.is_some()
            || self.department.is_some()
            || self.author.is_some()
            || self.reviewer.is_some()
            || self.document_id.is_some()
            || self.revision.is_some()
            || self.date.is_some()
    }
}

#[cfg(test)]
#[path = "layout.test.rs"]
mod tests;
