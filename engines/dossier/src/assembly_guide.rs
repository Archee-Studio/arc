use std::collections::BTreeSet;

use arc_syntax::Lines as _;

const EXPLODE_STEP_MM: f64 = 45.0;
const HEAVY_LIFT_KG: f64 = 15.0;

const ISO_898_8_8_TABLE: &[(u32, f64, &str)] = &[
    (3, 1.2, "2.5 mm hex key / 5.5 mm socket"),
    (4, 2.9, "3 mm hex key / 7 mm socket"),
    (5, 5.9, "4 mm hex key / 8 mm socket"),
    (6, 10.1, "5 mm hex key / 10 mm socket"),
    (8, 24.6, "6 mm hex key / 13 mm socket"),
    (10, 48.0, "8 mm hex key / 17 mm socket"),
    (12, 84.0, "10 mm hex key / 19 mm socket"),
    (16, 206.0, "14 mm hex key / 24 mm socket"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepOrder {
    Assembly,
    Disassembly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FitKind {
    Standard,
    PressFit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AssemblyStepInput {
    pub step_no: u32,
    pub part_path: String,
    pub part_name: String,
    pub axis: [f64; 3],
    pub mass_kg: f64,
    pub fastener_size: Option<String>,
    pub fit_note: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AssemblyStep {
    pub step_no: u32,
    pub title: String,
    pub part_path: String,
    pub insert_direction: String,
    pub tool_required: String,
    pub torque_nm: Option<f64>,
    pub caution: Option<String>,
    pub exploded_offset_mm: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct AssemblyBooklet {
    pub title: String,
    pub total_steps: usize,
    pub tools_list: Vec<String>,
    pub steps: Vec<AssemblyStep>,
    pub markdown: String,
    pub exploded_svg: String,
}

fn parse_metric_size(raw: &str) -> Option<u32> {
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes.get(i)?;
        if *ch == b'M' || *ch == b'm' {
            let prev_ok = i == 0 || bytes.get(i - 1).is_some_and(|b| !b.is_ascii_alphabetic());
            let mut j = i + 1;
            let mut value: u32 = 0;
            let mut has_digit = false;
            while let Some(&digit) = bytes.get(j) {
                if digit.is_ascii_digit() {
                    value = value
                        .saturating_mul(10)
                        .saturating_add(u32::from(digit - b'0'));
                    has_digit = true;
                    j += 1;
                } else {
                    break;
                }
            }
            if prev_ok && has_digit {
                return Some(value);
            }
        }
        i += 1;
    }
    None
}

fn lookup_fastener_spec(size: &str) -> Option<(f64, &'static str)> {
    let nom = parse_metric_size(size)?;
    ISO_898_8_8_TABLE
        .iter()
        .find(|&&(m, _, _)| m == nom)
        .map(|&(_, torque, tool)| (torque, tool))
}

fn normalize_axis(axis: [f64; 3]) -> Option<[f64; 3]> {
    let [ax, ay, az] = axis;
    if !ax.is_finite() || !ay.is_finite() || !az.is_finite() {
        return None;
    }
    let mag = (ax * ax + ay * ay + az * az).sqrt();
    if mag <= 1e-9 {
        return None;
    }
    Some([ax / mag, ay / mag, az / mag])
}

fn direction_label(unit: Option<[f64; 3]>) -> String {
    let Some([ux, uy, uz]) = unit else {
        return "Datum placement".to_owned();
    };
    let mut parts = Vec::new();
    if ux.abs() > 0.25 {
        parts.push(if ux > 0.0 { "+X" } else { "-X" });
    }
    if uy.abs() > 0.25 {
        parts.push(if uy > 0.0 { "+Y" } else { "-Y" });
    }
    if uz.abs() > 0.25 {
        parts.push(if uz > 0.0 { "+Z" } else { "-Z" });
    }
    if parts.is_empty() {
        "Datum placement".to_owned()
    } else if parts.len() == 1 {
        parts.first().copied().unwrap_or("+Z").to_owned()
    } else {
        format!("{} ({ux:.2}, {uy:.2}, {uz:.2})", parts.join("/"))
    }
}

fn classify_fit(fit_note: Option<&str>) -> FitKind {
    let Some(note) = fit_note else {
        return FitKind::Standard;
    };
    let low = note.to_ascii_lowercase();
    let press = [
        "press",
        "interference",
        "shrink",
        "p6",
        "r6",
        "s6",
        "u6",
        "thermal",
    ]
    .iter()
    .any(|tok| low.contains(tok));
    if press {
        FitKind::PressFit
    } else {
        FitKind::Standard
    }
}

fn build_caution(input: &AssemblyStepInput, fit: FitKind) -> Option<String> {
    let mut notes = Vec::new();
    if input.mass_kg.is_finite() && input.mass_kg >= HEAVY_LIFT_KG {
        notes.push(format!(
            "Heavy lift ({:.1} kg): use two-person lift or hoist",
            input.mass_kg
        ));
    }
    if fit == FitKind::PressFit {
        let detail = input.fit_note.as_deref().unwrap_or("press fit");
        notes.push(format!(
            "Press fit ({detail}): press square on inner face only; avoid shock blows"
        ));
    }
    if notes.is_empty() {
        None
    } else {
        Some(notes.join("; "))
    }
}

fn infer_tool_and_torque(input: &AssemblyStepInput, fit: FitKind) -> (String, Option<f64>) {
    if let Some(size) = input.fastener_size.as_deref() {
        if let Some((torque, tool)) = lookup_fastener_spec(size) {
            return (tool.to_owned(), Some(torque));
        }
        return (format!("Torque wrench ({})", size.trim()), None);
    }
    if fit == FitKind::PressFit {
        return ("Arbor press / induction heater".to_owned(), None);
    }
    if input.mass_kg.is_finite() && input.mass_kg >= HEAVY_LIFT_KG {
        return ("Lifting sling / soft mallet".to_owned(), None);
    }
    ("By hand".to_owned(), None)
}

fn step_title(step_no: u32, input: &AssemblyStepInput) -> String {
    if step_no == 1 {
        format!("Seat base: {}", input.part_name)
    } else if let Some(size) = input.fastener_size.as_deref() {
        format!("Fasten {} ({})", input.part_name, size.trim())
    } else {
        format!("Install {}", input.part_name)
    }
}

fn md_cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\r', '\n'], " ")
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn ln(out: &mut String, text: &str) {
    out.push_str(text);
    out.push('\n');
}

fn render_markdown(title: &str, tools: &[String], steps: &[AssemblyStep]) -> String {
    let mut out = String::new();
    out.line(format_args!("# {title}"));
    out.push('\n');
    out.line(format_args!("Total steps: {}", steps.len()));
    ln(&mut out, "Fastener torque basis: ISO 898-1 Class 8.8 (dry)");
    out.push('\n');
    ln(&mut out, "## Required Tools");
    out.push('\n');
    if tools.is_empty() {
        ln(&mut out, "- None");
    } else {
        for tool in tools {
            out.line(format_args!("- {tool}"));
        }
    }
    out.push('\n');
    ln(&mut out, "## Build Sequence");
    out.push('\n');
    ln(
        &mut out,
        "| Step | Action | Part Path | Direction | Tool | Torque (Nm) | Caution |",
    );
    ln(&mut out, "| ---: | --- | --- | --- | --- | ---: | --- |");
    for step in steps {
        let torque = step
            .torque_nm
            .map_or_else(|| "\u{2013}".to_owned(), |t| format!("{t:.1}"));
        let caution = step.caution.as_deref().unwrap_or("\u{2013}");
        out.line(format_args!(
            "| {} | {} | `{}` | {} | {} | {} | {} |",
            step.step_no,
            md_cell(&step.title),
            md_cell(&step.part_path),
            md_cell(&step.insert_direction),
            md_cell(&step.tool_required),
            torque,
            md_cell(caution)
        ));
    }
    out.push('\n');
    ln(&mut out, "## Step-by-Step Instructions");
    for step in steps {
        let [ox, oy, oz] = step.exploded_offset_mm;
        out.push('\n');
        out.line(format_args!("### Step {}. {}", step.step_no, step.title));
        out.line(format_args!("- **Part:** `{}`", step.part_path));
        out.line(format_args!(
            "- **Insert direction:** {}",
            step.insert_direction
        ));
        out.line(format_args!("- **Tool:** {}", step.tool_required));
        if let Some(torque) = step.torque_nm {
            out.line(format_args!(
                "- **Torque:** {torque:.1} Nm (ISO 898-1 Class 8.8, dry)"
            ));
        }
        out.line(format_args!(
            "- **Exploded offset (mm):** [{ox:.1}, {oy:.1}, {oz:.1}]"
        ));
        if let Some(caution) = step.caution.as_deref() {
            out.line(format_args!("> **Caution:** {caution}"));
        }
    }
    out
}

fn render_exploded_svg(title: &str, steps: &[AssemblyStep]) -> String {
    let count = steps.len().max(1);
    let row_h = 74.0;
    let width = 820.0;
    let height = 110.0 + f64::from(u32::try_from(count).unwrap_or(1)) * row_h;
    let mut svg = String::new();

    out_svg_header(&mut svg, title, width, height);
    let spine_x = 185.0;
    let total = steps.len();
    for (idx, step) in steps.iter().enumerate() {
        let rev = total.saturating_sub(1).saturating_sub(idx);
        let cy = 112.0 + f64::from(u32::try_from(rev).unwrap_or(0)) * row_h;
        let [ox, oy, _] = step.exploded_offset_mm;
        let bx = spine_x + (ox * 0.14 - oy * 0.08).clamp(-42.0, 42.0);
        let (box_w, box_h) = (190.0, 40.0);
        let (box_x, box_y) = (bx - box_w * 0.5, cy - box_h * 0.5);
        let stroke = if step.caution.is_some() {
            "#b45309"
        } else {
            "#334155"
        };
        let fill = if idx == 0 { "#e2e8f0" } else { "#ffffff" };
        let balloon_x = 52.0;

        svg.line(format_args!(
            "  <rect x=\"{box_x:.1}\" y=\"{box_y:.1}\" width=\"{box_w:.1}\" height=\"{box_h:.1}\" rx=\"6\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"1.5\"/>"
        ));
        svg.line(format_args!(
            "  <text x=\"{bx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11\" font-weight=\"600\" fill=\"#0f172a\">{}</text>",
            cy + 4.0,
            xml_escape(&step.title)
        ));
        svg.line(format_args!(
            "  <line x1=\"{:.1}\" y1=\"{cy:.1}\" x2=\"{box_x:.1}\" y2=\"{cy:.1}\" stroke=\"#64748b\" stroke-width=\"1\" stroke-dasharray=\"3,3\"/>",
            balloon_x + 16.0
        ));
        svg.line(format_args!(
            "  <circle cx=\"{balloon_x:.1}\" cy=\"{cy:.1}\" r=\"16\" fill=\"#0f172a\"/>"
        ));
        svg.line(format_args!(
            "  <text x=\"{balloon_x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"12\" font-weight=\"700\" fill=\"#ffffff\">{}</text>",
            cy + 4.5,
            step.step_no
        ));

        if idx > 0 {
            let y_start = cy + box_h * 0.5 + 2.0;
            let y_end = cy + row_h - box_h * 0.5 - 4.0;
            svg.line(format_args!(
                "  <line x1=\"{spine_x:.1}\" y1=\"{y_start:.1}\" x2=\"{spine_x:.1}\" y2=\"{y_end:.1}\" stroke=\"#2563eb\" stroke-width=\"2\" marker-end=\"url(#arrow)\"/>"
            ));
        }

        let torque_label = step
            .torque_nm
            .map_or_else(String::new, |t| format!(" | {t:.1} Nm"));
        let meta = format!(
            "{}{} — {}",
            step.insert_direction, torque_label, step.tool_required
        );
        svg.line(format_args!(
            "  <text x=\"325\" y=\"{:.1}\" font-size=\"11\" font-weight=\"600\" fill=\"#1e293b\">{}</text>",
            cy - 2.0,
            xml_escape(&meta)
        ));
        svg.line(format_args!(
            "  <text x=\"325\" y=\"{:.1}\" font-size=\"10\" fill=\"#64748b\">path: {}</text>",
            cy + 13.0,
            xml_escape(&step.part_path)
        ));
        if let Some(caution) = step.caution.as_deref() {
            svg.line(format_args!(
                "  <text x=\"325\" y=\"{:.1}\" font-size=\"9.5\" font-weight=\"600\" fill=\"#b45309\">! {}</text>",
                cy + 26.0,
                xml_escape(caution)
            ));
        }
    }

    if steps.is_empty() {
        ln(
            &mut svg,
            "  <text x=\"410\" y=\"120\" text-anchor=\"middle\" font-size=\"13\" fill=\"#64748b\">No assembly steps provided.</text>",
        );
    }
    ln(&mut svg, "</svg>");
    svg
}

fn out_svg_header(svg: &mut String, title: &str, width: f64, height: f64) {
    svg.line(format_args!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width:.0} {height:.0}\" width=\"{width:.0}\" height=\"{height:.0}\" font-family=\"ui-sans-serif, system-ui, sans-serif\">"
    ));
    ln(svg, "  <defs>");
    ln(
        svg,
        "    <marker id=\"arrow\" viewBox=\"0 0 10 10\" refX=\"8\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\">",
    );
    ln(
        svg,
        "      <path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"#2563eb\"/>",
    );
    ln(svg, "    </marker>");
    ln(svg, "  </defs>");
    svg.line(format_args!(
        "  <rect x=\"0\" y=\"0\" width=\"{width:.0}\" height=\"{height:.0}\" fill=\"#f8fafc\" stroke=\"#cbd5e1\" stroke-width=\"1.5\"/>"
    ));
    svg.line(format_args!(
        "  <text x=\"28\" y=\"38\" font-size=\"18\" font-weight=\"700\" fill=\"#0f172a\">{} — Exploded Assembly Order</text>",
        xml_escape(title)
    ));
    ln(
        svg,
        "  <text x=\"28\" y=\"58\" font-size=\"11\" fill=\"#475569\">Read bottom-to-top or follow numbered balloons (1 = base datum). Arrows show insertion toward assembly core.</text>",
    );
    svg.line(format_args!(
        "  <line x1=\"28\" y1=\"70\" x2=\"{:.0}\" y2=\"70\" stroke=\"#cbd5e1\" stroke-width=\"1\"/>",
        width - 28.0
    ));
}

#[must_use]
pub fn build_assembly_booklet(
    title: &str,
    parts: &[AssemblyStepInput],
    order: StepOrder,
) -> AssemblyBooklet {
    let mut ordered: Vec<&AssemblyStepInput> = parts.iter().collect();
    ordered.sort_by_key(|p| p.step_no);
    if order == StepOrder::Disassembly {
        ordered.reverse();
    }

    let mut tools_seen = BTreeSet::new();
    let mut tools_list = Vec::new();
    let mut steps = Vec::with_capacity(ordered.len());

    for (idx, input) in ordered.into_iter().enumerate() {
        let step_no = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        let unit_axis = normalize_axis(input.axis);
        let insert_direction = direction_label(unit_axis);
        let fit = classify_fit(input.fit_note.as_deref());
        let (tool_required, torque_nm) = infer_tool_and_torque(input, fit);
        let caution = build_caution(input, fit);
        let scale = f64::from(u32::try_from(idx).unwrap_or(0)) * EXPLODE_STEP_MM;
        let exploded_offset_mm = unit_axis.map_or([0.0, 0.0, 0.0], |[ux, uy, uz]| {
            [ux * scale, uy * scale, uz * scale]
        });

        if tools_seen.insert(tool_required.clone()) {
            tools_list.push(tool_required.clone());
        }

        steps.push(AssemblyStep {
            step_no,
            title: step_title(step_no, input),
            part_path: input.part_path.clone(),
            insert_direction,
            tool_required,
            torque_nm,
            caution,
            exploded_offset_mm,
        });
    }

    let markdown = render_markdown(title, &tools_list, &steps);
    let exploded_svg = render_exploded_svg(title, &steps);

    AssemblyBooklet {
        title: title.to_owned(),
        total_steps: steps.len(),
        tools_list,
        steps,
        markdown,
        exploded_svg,
    }
}

#[cfg(test)]
#[path = "assembly_guide.test.rs"]
mod tests;
