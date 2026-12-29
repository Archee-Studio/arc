use crate::plain::SheetLayout;
use crate::plain::sheet::MM_PER_METER;

fn fmt_num(v: f64) -> String {
    let clean = if v == 0.0 || v.abs() < 5e-5 { 0.0 } else { v };
    format!("{clean:.4}")
}

fn clean_text(input: &str) -> String {
    input
        .chars()
        .map(|ch| if ch == '\n' || ch == '\r' { ' ' } else { ch })
        .collect()
}

fn push_pair(out: &mut String, code: u16, value: &str) {
    out.push_str(&code.to_string());
    out.push('\n');
    out.push_str(value);
    out.push('\n');
}

fn write_line(out: &mut String, layer: &str, x0: f64, y0: f64, x1: f64, y1: f64) {
    push_pair(out, 0, "LINE");
    push_pair(out, 8, layer);
    push_pair(out, 10, &fmt_num(x0));
    push_pair(out, 20, &fmt_num(y0));
    push_pair(out, 30, "0.0000");
    push_pair(out, 11, &fmt_num(x1));
    push_pair(out, 21, &fmt_num(y1));
    push_pair(out, 31, "0.0000");
}

fn write_rect(out: &mut String, layer: &str, x0: f64, y0: f64, x1: f64, y1: f64) {
    write_line(out, layer, x0, y0, x1, y0);
    write_line(out, layer, x1, y0, x1, y1);
    write_line(out, layer, x1, y1, x0, y1);
    write_line(out, layer, x0, y1, x0, y0);
}

fn write_text(out: &mut String, layer: &str, x: f64, y: f64, height: f64, text: &str) {
    push_pair(out, 0, "TEXT");
    push_pair(out, 8, layer);
    push_pair(out, 10, &fmt_num(x));
    push_pair(out, 20, &fmt_num(y));
    push_pair(out, 30, "0.0000");
    push_pair(out, 40, &fmt_num(height));
    push_pair(out, 1, &clean_text(text));
}

fn write_layer(out: &mut String, name: &str, color: u16, ltype: &str) {
    push_pair(out, 0, "LAYER");
    push_pair(out, 2, name);
    push_pair(out, 70, "0");
    push_pair(out, 62, &color.to_string());
    push_pair(out, 6, ltype);
}

#[must_use]
pub fn encode_dxf(layout: &SheetLayout) -> String {
    let (sheet_w, sheet_h) = layout.sheet.dimensions_mm();
    let mut out = String::with_capacity(8192);

    push_pair(&mut out, 0, "SECTION");
    push_pair(&mut out, 2, "HEADER");
    push_pair(&mut out, 9, "$ACADVER");
    push_pair(&mut out, 1, "AC1009");
    push_pair(&mut out, 9, "$INSUNITS");
    push_pair(&mut out, 70, "4");
    push_pair(&mut out, 9, "$EXTMIN");
    push_pair(&mut out, 10, "0.0000");
    push_pair(&mut out, 20, "0.0000");
    push_pair(&mut out, 30, "0.0000");
    push_pair(&mut out, 9, "$EXTMAX");
    push_pair(&mut out, 10, &fmt_num(sheet_w));
    push_pair(&mut out, 20, &fmt_num(sheet_h));
    push_pair(&mut out, 30, "0.0000");
    push_pair(&mut out, 0, "ENDSEC");

    push_pair(&mut out, 0, "SECTION");
    push_pair(&mut out, 2, "TABLES");
    push_pair(&mut out, 0, "TABLE");
    push_pair(&mut out, 2, "LTYPE");
    push_pair(&mut out, 70, "2");
    push_pair(&mut out, 0, "LTYPE");
    push_pair(&mut out, 2, "CONTINUOUS");
    push_pair(&mut out, 70, "0");
    push_pair(&mut out, 3, "Solid line");
    push_pair(&mut out, 72, "65");
    push_pair(&mut out, 73, "0");
    push_pair(&mut out, 40, "0.0");
    push_pair(&mut out, 0, "LTYPE");
    push_pair(&mut out, 2, "HIDDEN");
    push_pair(&mut out, 70, "0");
    push_pair(&mut out, 3, "Hidden dash");
    push_pair(&mut out, 72, "65");
    push_pair(&mut out, 73, "2");
    push_pair(&mut out, 40, "4.0");
    push_pair(&mut out, 49, "2.5");
    push_pair(&mut out, 49, "-1.5");
    push_pair(&mut out, 0, "ENDTAB");

    push_pair(&mut out, 0, "TABLE");
    push_pair(&mut out, 2, "LAYER");
    push_pair(&mut out, 70, "5");
    write_layer(&mut out, "OBJECT", 7, "CONTINUOUS");
    write_layer(&mut out, "HIDDEN", 8, "HIDDEN");
    write_layer(&mut out, "BORDER", 7, "CONTINUOUS");
    write_layer(&mut out, "TEXT", 7, "CONTINUOUS");
    write_layer(&mut out, "ANNOT", 3, "CONTINUOUS");
    push_pair(&mut out, 0, "ENDTAB");
    push_pair(&mut out, 0, "ENDSEC");

    push_pair(&mut out, 0, "SECTION");
    push_pair(&mut out, 2, "ENTITIES");

    let b = layout.border;
    write_rect(&mut out, "BORDER", b.x0, b.y0, b.x1, b.y1);

    let tb = &layout.title_block;
    let tr = tb.rect;
    let mid_y = tr.y0 + 0.5 * tr.height();
    let split_x = tr.x0 + 115.0;
    write_rect(&mut out, "BORDER", tr.x0, tr.y0, tr.x1, tr.y1);
    write_line(&mut out, "BORDER", tr.x0, mid_y, tr.x1, mid_y);
    write_line(&mut out, "BORDER", split_x, tr.y0, split_x, tr.y1);

    write_text(&mut out, "TEXT", tr.x0 + 4.0, mid_y + 5.0, 4.5, &tb.title);
    let std_proj = format!("{} | {}", tb.standard_code, tb.projection_label);
    write_text(&mut out, "TEXT", tr.x0 + 4.0, tr.y0 + 6.0, 3.0, &std_proj);
    let sheet_scale = format!("{} SCALE {}", tb.sheet_code, tb.scale_label);
    write_text(
        &mut out,
        "TEXT",
        split_x + 4.0,
        mid_y + 5.5,
        3.2,
        &sheet_scale,
    );
    let digest_short = tb
        .world_digest_hex
        .get(..16)
        .unwrap_or(&tb.world_digest_hex);
    let digest_label = format!("DIGEST {digest_short}");
    write_text(
        &mut out,
        "TEXT",
        split_x + 4.0,
        tr.y0 + 6.0,
        2.6,
        &digest_label,
    );

    let scale_mm_per_m = layout.scale.factor() * MM_PER_METER;
    for placement in &layout.views {
        let vb = placement.viewbox;
        let cx_model = 0.5 * (placement.view.min_x + placement.view.max_x);
        let cy_model = 0.5 * (placement.view.min_y + placement.view.max_y);
        let cx_sheet = 0.5 * (vb.x0 + vb.x1);
        let cy_sheet = 0.5 * (vb.y0 + vb.y1);

        for seg in &placement.view.segments {
            let x0 = cx_sheet + (seg.x0 - cx_model) * scale_mm_per_m;
            let y0 = cy_sheet + (seg.y0 - cy_model) * scale_mm_per_m;
            let x1 = cx_sheet + (seg.x1 - cx_model) * scale_mm_per_m;
            let y1 = cy_sheet + (seg.y1 - cy_model) * scale_mm_per_m;
            let layer = if seg.hidden { "HIDDEN" } else { "OBJECT" };
            write_line(&mut out, layer, x0, y0, x1, y1);
        }

        write_text(
            &mut out,
            "TEXT",
            cx_sheet - 6.0,
            vb.y0 - 6.0,
            3.5,
            placement.view.view.label(),
        );
    }

    push_pair(&mut out, 0, "ENDSEC");
    push_pair(&mut out, 0, "EOF");
    out
}
