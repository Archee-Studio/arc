use crate::emit::format::{push_csv_field, push_json_escaped};
use crate::emit::types::{BomLine, Compiled};
use arc_sys::format::{Carries, File, Format, Made, Work, unmarked};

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

fn render_bom_json(input: &Compiled, lines: &[BomLine]) -> String {
    let total_instances: usize = lines.iter().map(|line| line.qty).sum();
    let unique_lines = lines.len();

    let mut out = String::with_capacity(lines.len().saturating_mul(140).saturating_add(256));
    out.push_str("{\n");
    out.push_str("  \"schema\": \"arc.bom.0.1.0\",\n");
    out.push_str("  \"design\": ");
    push_json_escaped(&mut out, &input.design_name);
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

fn write(work: &Work<'_>) -> Result<Made, String> {
    let input = work.shelf.need::<Compiled>()?;
    if let Some(why) = &input.missing {
        return Err(format!("no parts list: {why}"));
    }
    let mut made = Made::default();
    if input.parts.is_empty() {
        made.notes.push(format!("`{}` has no solid part, so its parts list is empty", work.name));
    }
    made.files.push(File::new("bom/bom.csv", render_bom_csv(&input.parts)));
    made.files.push(File::new("bom/bom.json", render_bom_json(&input, &input.parts)));
    Ok(made)
}

pub(crate) const FORMAT: Format = Format {
    name: "bom",
    endings: &["csv", "json"],
    settings: &[],
    carries: Carries::Table,
    without: "shapes and sizes",
    known: unmarked,
    write: Some(write),
    read: None,
};
