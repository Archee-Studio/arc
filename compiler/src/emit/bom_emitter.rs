use crate::emit::error::EmitError;
use crate::emit::format::{push_csv_field, push_json_escaped};
use crate::emit::registry::ViewEmitter;
use crate::emit::types::{Artifact, BomLine, EmitInput, ViewKind};

fn render_bom_csv(lines: &[BomLine]) -> String {
    let mut out = String::with_capacity(lines.len().saturating_mul(96).saturating_add(64));
    out.push_str("number,name,qty,material,bodies\n");
    for line in lines {
        out.push_str(&format!("{},", line.number));
        push_csv_field(&mut out, &line.name);
        out.push_str(&format!(",{},", line.qty));
        push_csv_field(&mut out, &line.material);
        out.push(',');
        push_csv_field(&mut out, &line.bodies.join(";"));
        out.push('\n');
    }
    out
}

fn render_bom_json(input: &EmitInput<'_>, lines: &[BomLine]) -> String {
    let total_instances: usize = lines.iter().map(|line| line.qty).sum();
    let unique_lines = lines.len();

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
    out.push_str("  \"lines\": [\n");
    for (idx, line) in lines.iter().enumerate() {
        out.push_str("    {\n");
        out.push_str(&format!("      \"number\": {},\n", line.number));
        out.push_str("      \"name\": ");
        push_json_escaped(&mut out, &line.name);
        out.push_str(",\n");
        out.push_str(&format!("      \"qty\": {},\n", line.qty));
        out.push_str("      \"material\": ");
        push_json_escaped(&mut out, &line.material);
        out.push_str(",\n");
        out.push_str("      \"bodies\": [");
        for (p_idx, body) in line.bodies.iter().enumerate() {
            if p_idx > 0 {
                out.push_str(", ");
            }
            push_json_escaped(&mut out, body);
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
        let csv = render_bom_csv(input.parts);
        let json = render_bom_json(input, input.parts);
        Ok(vec![
            Artifact::new("bom/bom.csv", csv.into_bytes())?,
            Artifact::new("bom/bom.json", json.into_bytes())?,
        ])
    }
}
