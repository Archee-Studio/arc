use std::collections::BTreeMap;

mod ansys;
mod gmsh;
mod nastran;
#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;

pub const ENDS: [&str; 5] = ["bdf", "nas", "cdb", "ans", "msh"];

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Model {
    pub format: String,
    pub nodes: usize,
    pub elements: BTreeMap<String, usize>,
    pub groups: Vec<String>,
    pub materials: usize,
    pub supports: usize,
    pub loads: usize,
    pub least: Option<[f64; 3]>,
    pub most: Option<[f64; 3]>,
    pub others: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SimulationError {
    #[error("this is not text; {0}")]
    Binary(&'static str),
    #[error("line {line}: {what}")]
    Broken { line: usize, what: String },
    #[error("{0}")]
    Unknown(String),
}

impl Model {
    fn named(format: impl Into<String>) -> Self {
        Self {
            format: format.into(),
            ..Self::default()
        }
    }

    fn node(&mut self, at: [f64; 3]) {
        self.nodes += 1;
        let least = self.least.get_or_insert(at);
        for (own, new) in least.iter_mut().zip(at) {
            *own = own.min(new);
        }
        let most = self.most.get_or_insert(at);
        for (own, new) in most.iter_mut().zip(at) {
            *own = own.max(new);
        }
    }

    fn element(&mut self, kind: impl Into<String>) {
        *self.elements.entry(kind.into()).or_default() += 1;
    }

    #[must_use]
    pub fn size(&self) -> Option<[f64; 3]> {
        let (least, most) = (self.least?, self.most?);
        Some([most[0] - least[0], most[1] - least[1], most[2] - least[2]])
    }

    #[must_use]
    pub fn told(&self) -> String {
        let mut lines = vec![self.format.clone(), format!("  nodes: {}", self.nodes)];
        let total: usize = self.elements.values().sum();
        let kinds: Vec<String> = self
            .elements
            .iter()
            .map(|(kind, count)| format!("{count} {kind}"))
            .collect();
        lines.push(if kinds.is_empty() {
            "  elements: 0".to_owned()
        } else {
            format!("  elements: {total} ({})", kinds.join(", "))
        });
        if let Some([x, y, z]) = self.size() {
            lines.push(format!(
                "  size: {x:.6} x {y:.6} x {z:.6}, in the unit of the file"
            ));
        }
        for (name, count) in [
            ("materials", self.materials),
            ("supports", self.supports),
            ("loads", self.loads),
        ] {
            if count > 0 {
                lines.push(format!("  {name}: {count}"));
            }
        }
        if !self.groups.is_empty() {
            lines.push(format!("  groups: {}", self.groups.join(", ")));
        }
        if !self.others.is_empty() {
            lines.push(format!(
                "  not opened: {}; the file takes them in, so the numbers above miss what they hold",
                self.others.join(", ")
            ));
        }
        lines.push(String::new());
        lines.join("\n")
    }
}

fn broken(line: usize, what: impl Into<String>) -> SimulationError {
    SimulationError::Broken {
        line,
        what: what.into(),
    }
}

pub fn parse(end: &str, bytes: &[u8]) -> Result<Model, SimulationError> {
    let end = end.to_ascii_lowercase();
    match end.as_str() {
        "msh" => gmsh::parse(text(
            bytes,
            "save the mesh as text: `gmsh FILE -save -format msh41 -o NEW.msh`",
        )?),
        "bdf" | "nas" => nastran::parse(text(bytes, "a Nastran deck is a text file")?),
        "cdb" | "ans" => ansys::parse(text(
            bytes,
            "write the archive as text: `CDWRITE, DB, FILE, CDB` in Mechanical APDL",
        )?),
        _ => Err(SimulationError::Unknown(format!(
            "`.{end}` is none of {}",
            ENDS.join(", ")
        ))),
    }
}

fn text<'a>(bytes: &'a [u8], fix: &'static str) -> Result<&'a str, SimulationError> {
    std::str::from_utf8(bytes)
        .ok()
        .filter(|text| !text.contains('\0'))
        .ok_or(SimulationError::Binary(fix))
}
