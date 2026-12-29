use crate::plain::SheetLayout;
use crate::plain::sheet::MM_PER_METER;

fn fmt_num(v: f64) -> String {
    let clean = if v == 0.0 || v.abs() < 5e-5 { 0.0 } else { v };
    format!("{clean:.4}")
}

fn push_line(out: &mut String, line: &str) {
    out.push_str(line);
    out.push('\n');
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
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

#[must_use]
pub fn encode_svg(layout: &SheetLayout) -> String {
    let (sheet_w, sheet_h) = layout.sheet.dimensions_mm();
    let mut out = String::with_capacity(8192);
    let svg_y = |sheet_y: f64| sheet_h - sheet_y;

    push_line(
        &mut out,
        &format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}mm\" height=\"{}mm\" viewBox=\"0 0 {} {}\">",
            fmt_num(sheet_w),
            fmt_num(sheet_h),
            fmt_num(sheet_w),
            fmt_num(sheet_h),
        ),
    );
    push_line(
        &mut out,
        &format!(
            "  <rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"#ffffff\" stroke=\"none\"/>",
            fmt_num(sheet_w),
            fmt_num(sheet_h),
        ),
    );

    let b = layout.border;
    push_line(
        &mut out,
        &format!(
            "  <rect id=\"sheet-border\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#000000\" stroke-width=\"0.7\"/>",
            fmt_num(b.x0),
            fmt_num(svg_y(b.y1)),
            fmt_num(b.width()),
            fmt_num(b.height()),
        ),
    );

    let scale_mm_per_m = layout.scale.factor() * MM_PER_METER;
    for placement in &layout.views {
        let slug = placement.view.view.id_slug();
        let vb = placement.viewbox;
        push_line(
            &mut out,
            &format!(
                "  <g id=\"view-{slug}\" data-view=\"{slug}\" data-x0=\"{}\" data-y0=\"{}\" data-x1=\"{}\" data-y1=\"{}\">",
                fmt_num(vb.x0),
                fmt_num(vb.y0),
                fmt_num(vb.x1),
                fmt_num(vb.y1),
            ),
        );
        let cx_model = 0.5 * (placement.view.min_x + placement.view.max_x);
        let cy_model = 0.5 * (placement.view.min_y + placement.view.max_y);
        let cx_sheet = 0.5 * (vb.x0 + vb.x1);
        let cy_sheet = 0.5 * (vb.y0 + vb.y1);

        for seg in &placement.view.segments {
            let x0 = cx_sheet + (seg.x0 - cx_model) * scale_mm_per_m;
            let y0 = svg_y(cy_sheet + (seg.y0 - cy_model) * scale_mm_per_m);
            let x1 = cx_sheet + (seg.x1 - cx_model) * scale_mm_per_m;
            let y1 = svg_y(cy_sheet + (seg.y1 - cy_model) * scale_mm_per_m);
            let topo = seg.topo_id.to_hex();
            if seg.hidden {
                push_line(
                    &mut out,
                    &format!(
                        "    <line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#555555\" stroke-width=\"0.25\" stroke-dasharray=\"2.5 1.5\" data-topo=\"{topo}\" data-hidden=\"true\"/>",
                        fmt_num(x0),
                        fmt_num(y0),
                        fmt_num(x1),
                        fmt_num(y1),
                    ),
                );
            } else {
                push_line(
                    &mut out,
                    &format!(
                        "    <line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#000000\" stroke-width=\"0.35\" data-topo=\"{topo}\" data-hidden=\"false\"/>",
                        fmt_num(x0),
                        fmt_num(y0),
                        fmt_num(x1),
                        fmt_num(y1),
                    ),
                );
            }
        }

        let label_y = svg_y(vb.y0 - 5.0);
        push_line(
            &mut out,
            &format!(
                "    <text x=\"{}\" y=\"{}\" font-family=\"sans-serif\" font-size=\"3.5\" text-anchor=\"middle\" fill=\"#000000\">{}</text>",
                fmt_num(cx_sheet),
                fmt_num(label_y),
                escape_xml(placement.view.view.label()),
            ),
        );
        push_line(&mut out, "  </g>");
    }

    let tb = &layout.title_block;
    let tr = tb.rect;
    let mid_y = tr.y0 + 0.5 * tr.height();
    let split_x = tr.x0 + 115.0;
    push_line(&mut out, "  <g id=\"title-block\">");
    push_line(
        &mut out,
        &format!(
            "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#ffffff\" stroke=\"#000000\" stroke-width=\"0.5\"/>",
            fmt_num(tr.x0),
            fmt_num(svg_y(tr.y1)),
            fmt_num(tr.width()),
            fmt_num(tr.height()),
        ),
    );
    push_line(
        &mut out,
        &format!(
            "    <line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#000000\" stroke-width=\"0.35\"/>",
            fmt_num(tr.x0),
            fmt_num(svg_y(mid_y)),
            fmt_num(tr.x1),
            fmt_num(svg_y(mid_y)),
        ),
    );
    push_line(
        &mut out,
        &format!(
            "    <line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#000000\" stroke-width=\"0.35\"/>",
            fmt_num(split_x),
            fmt_num(svg_y(tr.y0)),
            fmt_num(split_x),
            fmt_num(svg_y(tr.y1)),
        ),
    );
    push_line(
        &mut out,
        &format!(
            "    <text x=\"{}\" y=\"{}\" font-family=\"sans-serif\" font-size=\"4.5\" font-weight=\"bold\" fill=\"#000000\">{}</text>",
            fmt_num(tr.x0 + 4.0),
            fmt_num(svg_y(mid_y + 6.0)),
            escape_xml(&tb.title),
        ),
    );
    push_line(
        &mut out,
        &format!(
            "    <text x=\"{}\" y=\"{}\" font-family=\"sans-serif\" font-size=\"3.0\" fill=\"#222222\">{} | {}</text>",
            fmt_num(tr.x0 + 4.0),
            fmt_num(svg_y(tr.y0 + 7.0)),
            escape_xml(&tb.standard_code),
            escape_xml(&tb.projection_label),
        ),
    );
    push_line(
        &mut out,
        &format!(
            "    <text x=\"{}\" y=\"{}\" font-family=\"sans-serif\" font-size=\"3.2\" fill=\"#000000\">{}  SCALE {}</text>",
            fmt_num(split_x + 4.0),
            fmt_num(svg_y(mid_y + 6.5)),
            escape_xml(&tb.sheet_code),
            escape_xml(&tb.scale_label),
        ),
    );
    let digest_short = tb
        .world_digest_hex
        .get(..16)
        .unwrap_or(&tb.world_digest_hex);
    push_line(
        &mut out,
        &format!(
            "    <text x=\"{}\" y=\"{}\" font-family=\"monospace\" font-size=\"2.6\" fill=\"#333333\">DIGEST {}</text>",
            fmt_num(split_x + 4.0),
            fmt_num(svg_y(tr.y0 + 7.0)),
            escape_xml(digest_short),
        ),
    );
    push_line(&mut out, "  </g>");
    push_line(&mut out, "</svg>");
    out
}
