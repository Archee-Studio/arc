use std::collections::{BTreeMap, BTreeSet};

use crate::mid::air::Digest;
use crate::mid::link::FoldedBody;

use crate::back::emit::error::EmitError;
use crate::back::emit::format::{push_csv_field, push_json_escaped};
use crate::back::emit::registry::ViewEmitter;
use crate::back::emit::types::{Artifact, BomLine, EmitInput, ViewKind};

struct BomAccumulator<'a> {
    representative_name: &'a str,
    qty: usize,
    packages: BTreeSet<&'a str>,
}

#[must_use]
pub fn aggregate_bom(folded_bodies: &[FoldedBody]) -> Vec<BomLine> {
    let mut grouped: BTreeMap<Digest, BomAccumulator<'_>> = BTreeMap::new();
    for body in folded_bodies {
        for inst in &body.instances {
            let entry = grouped
                .entry(body.body_digest)
                .or_insert_with(|| BomAccumulator {
                    representative_name: inst.name.as_str(),
                    qty: 0,
                    packages: BTreeSet::new(),
                });
            if inst.name.as_str() < entry.representative_name {
                entry.representative_name = inst.name.as_str();
            }
            entry.qty = entry.qty.saturating_add(1);
            let _ = entry.packages.insert(inst.package.as_str());
        }
    }

    grouped
        .into_iter()
        .map(|(body_digest, acc)| BomLine {
            body_digest,
            representative_name: acc.representative_name.to_owned(),
            qty: acc.qty,
            packages: acc.packages.into_iter().map(str::to_owned).collect(),
        })
        .collect()
}

fn render_bom_csv(lines: &[BomLine]) -> String {
    let mut out = String::with_capacity(lines.len().saturating_mul(96).saturating_add(64));
    out.push_str("body_digest,representative_name,qty,packages\n");
    for line in lines {
        let digest = line.body_digest.to_string();
        push_csv_field(&mut out, &digest);
        out.push(',');
        push_csv_field(&mut out, &line.representative_name);
        out.push(',');
        out.push_str(&format!("{}", line.qty));
        out.push(',');
        let pkgs = line.packages.join(";");
        push_csv_field(&mut out, &pkgs);
        out.push('\n');
    }
    out
}

fn render_bom_json(input: &EmitInput<'_>, lines: &[BomLine]) -> String {
    let total_instances: usize = lines.iter().map(|line| line.qty).sum();
    let unique_lines = lines.len();
    let folded_duplicates = total_instances.saturating_sub(unique_lines);

    let mut out = String::with_capacity(lines.len().saturating_mul(140).saturating_add(256));
    out.push_str("{\n");
    out.push_str("  \"schema\": \"arc.bom.0.1.0\",\n");
    out.push_str("  \"design\": ");
    push_json_escaped(&mut out, input.design_name);
    out.push_str(",\n");
    out.push_str(&format!(
        "  \"world_digest\": \"{}\",\n",
        input.linked.world_digest
    ));
    out.push_str(&format!("  \"total_instances\": {total_instances},\n"));
    out.push_str(&format!("  \"unique_lines\": {unique_lines},\n"));
    out.push_str(&format!("  \"folded_duplicates\": {folded_duplicates},\n"));
    out.push_str("  \"lines\": [\n");
    for (idx, line) in lines.iter().enumerate() {
        out.push_str("    {\n");
        out.push_str(&format!("      \"body_digest\": \"{}\",\n", line.body_digest));
        out.push_str("      \"representative_name\": ");
        push_json_escaped(&mut out, &line.representative_name);
        out.push_str(",\n");
        out.push_str(&format!("      \"qty\": {},\n", line.qty));
        out.push_str("      \"packages\": [");
        for (p_idx, pkg) in line.packages.iter().enumerate() {
            if p_idx > 0 {
                out.push_str(", ");
            }
            push_json_escaped(&mut out, pkg);
        }
        out.push_str("]\n");
        if idx + 1 < lines.len() {
            out.push_str("    },\n");
        } else {
            out.push_str("    }\n");
        }
    }
    out.push_str("  ]\n");
    out.push_str("}\n");
    out
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BomEmitter;

impl BomEmitter {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl ViewEmitter for BomEmitter {
    fn kind(&self) -> ViewKind {
        ViewKind::Bom
    }

    fn emit(&self, input: &EmitInput<'_>) -> Result<Vec<Artifact>, EmitError> {
        let lines = aggregate_bom(&input.linked.folded_bodies);
        let csv = render_bom_csv(&lines);
        let json = render_bom_json(input, &lines);
        Ok(vec![
            Artifact::new("bom/bom.csv", csv.into_bytes())?,
            Artifact::new("bom/bom.json", json.into_bytes())?,
        ])
    }
}
