use arc_paper_design::{Node, Value};

#[derive(Debug, Clone, PartialEq)]
pub enum Known {
    Size {
        si: f64,
        dims: [i16; 5],
        fit: String,
    },
    Text(String),
    Flag(bool),
}

const MILLI: f64 = 1e-3;
const STEP: i32 = 6;

fn flat(path: &str, value: &Value, out: &mut Vec<(String, Known)>) {
    match value {
        Value::Number(number) => {
            let dims = number.dims.map(i16::from);
            let lengths = dims.first().copied().map_or(0, i32::from) / STEP;
            let known = Known::Size {
                si: number.base * MILLI.powi(lengths),
                dims,
                fit: number.fit.clone().unwrap_or_default(),
            };
            out.push((path.to_owned(), known));
        }
        Value::Text(text) => out.push((path.to_owned(), Known::Text(text.clone()))),
        Value::Flag(flag) => out.push((path.to_owned(), Known::Flag(*flag))),
        Value::List(items) => {
            for (index, item) in items.iter().enumerate() {
                flat(&format!("{path}.{index}"), item, out);
            }
        }
        Value::Record(fields) => {
            for (name, item) in fields {
                flat(&format!("{path}.{name}"), item, out);
            }
        }
        Value::Thing { .. } => {}
    }
}

pub(crate) fn all(root: &Node) -> Vec<(String, Known)> {
    let mut out = Vec::new();
    for node in root.walk() {
        for fact in node.facts.iter().filter(|fact| !fact.hidden) {
            flat(
                &format!("{}.{}", node.path, fact.name),
                &fact.value,
                &mut out,
            );
        }
    }
    out
}

pub(crate) fn poses(root: &Node) -> Vec<(String, Vec<[f64; 9]>)> {
    let row = |node: &Node| {
        let rows = node.poses.iter().map(|pose| {
            [
                pose.at.x * MILLI,
                pose.at.y * MILLI,
                pose.at.z * MILLI,
                pose.x.x,
                pose.x.y,
                pose.x.z,
                pose.y.x,
                pose.y.y,
                pose.y.z,
            ]
        });
        (node.path.clone(), rows.collect())
    };
    root.walk().map(row).collect()
}
