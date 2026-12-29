use crate::drawing_2d::{Draft2DEntity, Draft2DSheetSpec, fmt_dim, is_tcvn_standard};
use crate::error::ApiError;

const SHEET_W: f64 = 420.0;
const SHEET_H: f64 = 297.0;
const VP_X0: f64 = 28.0;
const VP_Y0: f64 = 18.0;
const VP_X1: f64 = 402.0;
const VP_Y1: f64 = 248.0;
const TB_W: f64 = 180.0;
const TB_H: f64 = 32.0;
const DIM_STROKE: &str = "stroke=\"#222222\" stroke-width=\"0.22\"";
const FONT: &str = "font-family=\"sans-serif\" font-size=\"3.2\"";

struct ViewMap {
    cx: f64,
    cy: f64,
    scale: f64,
    vp_cx: f64,
    vp_cy: f64,
}

impl ViewMap {
    fn from_entities(entities: &[Draft2DEntity]) -> Self {
        let (cx, cy, scale) = compute_view_transform(entities);
        Self { cx, cy, scale, vp_cx: 0.5 * (VP_X0 + VP_X1), vp_cy: 0.5 * (VP_Y0 + VP_Y1) }
    }

    fn map(&self, mx: f64, my: f64) -> (f64, f64) {
        (self.vp_cx + (mx - self.cx) * self.scale, self.vp_cy - (my - self.cy) * self.scale)
    }
}

fn push_line(out: &mut String, line: &str) {
    out.push_str(line);
    out.push('\n');
}

pub fn render_2d_sheet_svg(spec: &Draft2DSheetSpec) -> Result<String, ApiError> {
    validate_spec(spec)?;
    let is_tcvn = is_tcvn_standard(&spec.standard);
    let vm = ViewMap::from_entities(&spec.entities);
    let mut svg = String::with_capacity(4096);
    push_line(
        &mut svg,
        &format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{SHEET_W:.0}mm\" height=\"{SHEET_H:.0}mm\" viewBox=\"0 0 {SHEET_W:.0} {SHEET_H:.0}\" data-mode=\"2d\" data-standard=\"{}\" data-has-3d-solid=\"{}\">",
            escape_xml(&spec.standard), spec.has_3d_solid
        ),
    );
    push_line(&mut svg, &format!("  <rect x=\"0\" y=\"0\" width=\"{SHEET_W:.0}\" height=\"{SHEET_H:.0}\" fill=\"#ffffff\" stroke=\"none\"/>"));
    push_line(&mut svg, "  <rect id=\"sheet-border\" x=\"20\" y=\"10\" width=\"390\" height=\"277\" fill=\"none\" stroke=\"#000000\" stroke-width=\"0.7\"/>");
    push_line(&mut svg, "  <g id=\"entities-2d\">");
    for entity in &spec.entities {
        write_entity(&mut svg, &vm, entity);
    }
    push_line(&mut svg, "  </g>");
    write_title_block(&mut svg, spec, vm.scale, is_tcvn);
    push_line(&mut svg, "</svg>");
    Ok(svg)
}

fn write_entity(svg: &mut String, vm: &ViewMap, entity: &Draft2DEntity) {
    match entity {
        Draft2DEntity::Line { name, x0_mm, y0_mm, x1_mm, y1_mm } => {
            let ((sx0, sy0), (sx1, sy1)) = (vm.map(*x0_mm, *y0_mm), vm.map(*x1_mm, *y1_mm));
            push_line(
                svg,
                &format!(
                    "    <line x1=\"{sx0:.3}\" y1=\"{sy0:.3}\" x2=\"{sx1:.3}\" y2=\"{sy1:.3}\" stroke=\"#111111\" stroke-width=\"0.50\" stroke-linecap=\"round\" data-kind=\"line\" data-entity=\"{}\" data-x0-mm=\"{x0_mm:.3}\" data-y0-mm=\"{y0_mm:.3}\" data-x1-mm=\"{x1_mm:.3}\" data-y1-mm=\"{y1_mm:.3}\"/>",
                    escape_xml(name)
                ),
            );
        }
        Draft2DEntity::Circle { name, cx_mm, cy_mm, r_mm } => {
            let (scx, scy) = vm.map(*cx_mm, *cy_mm);
            let sr = *r_mm * vm.scale;
            write_circle(svg, "circle", name, (scx, scy, sr), (*cx_mm, *cy_mm, *r_mm));
            write_centerline(svg, scx, scy, sr + 2.5);
        }
        Draft2DEntity::Arc { name, cx_mm, cy_mm, r_mm, start_deg, end_deg } => {
            let (scx, scy) = vm.map(*cx_mm, *cy_mm);
            let sr = *r_mm * vm.scale;
            let delta = *end_deg - *start_deg;
            if delta.abs() >= 359.999 {
                write_circle(svg, "arc", name, (scx, scy, sr), (*cx_mm, *cy_mm, *r_mm));
            } else {
                let (sr_a, er_a) = (start_deg.to_radians(), end_deg.to_radians());
                let (sx0, sy0) = vm.map(*cx_mm + *r_mm * sr_a.cos(), *cy_mm + *r_mm * sr_a.sin());
                let (sx1, sy1) = vm.map(*cx_mm + *r_mm * er_a.cos(), *cy_mm + *r_mm * er_a.sin());
                let (large, sweep) = (u8::from(delta.abs() > 180.0), u8::from(delta < 0.0));
                push_line(
                    svg,
                    &format!(
                        "    <path d=\"M {sx0:.3} {sy0:.3} A {sr:.3} {sr:.3} 0 {large} {sweep} {sx1:.3} {sy1:.3}\" fill=\"none\" stroke=\"#111111\" stroke-width=\"0.50\" stroke-linecap=\"round\" data-kind=\"arc\" data-entity=\"{}\" data-cx-mm=\"{cx_mm:.3}\" data-cy-mm=\"{cy_mm:.3}\" data-r-mm=\"{r_mm:.3}\"/>",
                        escape_xml(name)
                    ),
                );
            }
            write_centerline(svg, scx, scy, sr + 2.5);
        }
        Draft2DEntity::LinearDim { label, x0_mm, y0_mm, x1_mm, y1_mm, offset_mm } => {
            write_linear_dim(svg, vm, label, (*x0_mm, *y0_mm), (*x1_mm, *y1_mm), *offset_mm);
        }
        Draft2DEntity::DiaDim { label, cx_mm, cy_mm, r_mm } => {
            let (scx, scy) = vm.map(*cx_mm, *cy_mm);
            write_dia_dim(svg, scx, scy, *r_mm * vm.scale, label);
        }
    }
}

fn write_circle(svg: &mut String, kind: &str, name: &str, s: (f64, f64, f64), m: (f64, f64, f64)) {
    push_line(
        svg,
        &format!(
            "    <circle cx=\"{:.3}\" cy=\"{:.3}\" r=\"{:.3}\" fill=\"none\" stroke=\"#111111\" stroke-width=\"0.50\" data-kind=\"{kind}\" data-entity=\"{}\" data-cx-mm=\"{:.3}\" data-cy-mm=\"{:.3}\" data-r-mm=\"{:.3}\"/>",
            s.0, s.1, s.2, escape_xml(name), m.0, m.1, m.2
        ),
    );
}

fn write_dim_line(svg: &mut String, a: (f64, f64), b: (f64, f64)) {
    push_line(svg, &format!("      <line x1=\"{:.3}\" y1=\"{:.3}\" x2=\"{:.3}\" y2=\"{:.3}\" {DIM_STROKE}/>", a.0, a.1, b.0, b.1));
}

fn validate_spec(spec: &Draft2DSheetSpec) -> Result<(), ApiError> {
    for entity in &spec.entities {
        let ok = match entity {
            Draft2DEntity::Line { x0_mm, y0_mm, x1_mm, y1_mm, .. } => {
                x0_mm.is_finite() && y0_mm.is_finite() && x1_mm.is_finite() && y1_mm.is_finite()
            }
            Draft2DEntity::Circle { cx_mm, cy_mm, r_mm, .. }
            | Draft2DEntity::DiaDim { cx_mm, cy_mm, r_mm, .. } => {
                if !r_mm.is_finite() || *r_mm <= 0.0 {
                    return Err(ApiError::InvalidInput { context: "circle or diameter radius must be finite and positive" });
                }
                cx_mm.is_finite() && cy_mm.is_finite()
            }
            Draft2DEntity::Arc { cx_mm, cy_mm, r_mm, start_deg, end_deg, .. } => {
                if !r_mm.is_finite() || *r_mm <= 0.0 {
                    return Err(ApiError::InvalidInput { context: "arc radius must be finite and positive" });
                }
                cx_mm.is_finite() && cy_mm.is_finite() && start_deg.is_finite() && end_deg.is_finite()
            }
            Draft2DEntity::LinearDim { x0_mm, y0_mm, x1_mm, y1_mm, offset_mm, .. } => {
                x0_mm.is_finite() && y0_mm.is_finite() && x1_mm.is_finite() && y1_mm.is_finite() && offset_mm.is_finite()
            }
        };
        if !ok {
            return Err(ApiError::InvalidInput { context: "2D entity contains non-finite coordinate" });
        }
    }
    Ok(())
}

fn compute_view_transform(entities: &[Draft2DEntity]) -> (f64, f64, f64) {
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    let mut extend = |x: f64, y: f64| {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    };
    for entity in entities {
        match entity {
            Draft2DEntity::Line { x0_mm, y0_mm, x1_mm, y1_mm, .. } => {
                extend(*x0_mm, *y0_mm);
                extend(*x1_mm, *y1_mm);
            }
            Draft2DEntity::Circle { cx_mm, cy_mm, r_mm, .. }
            | Draft2DEntity::Arc { cx_mm, cy_mm, r_mm, .. }
            | Draft2DEntity::DiaDim { cx_mm, cy_mm, r_mm, .. } => {
                extend(*cx_mm - *r_mm, *cy_mm - *r_mm);
                extend(*cx_mm + *r_mm, *cy_mm + *r_mm);
            }
            Draft2DEntity::LinearDim { x0_mm, y0_mm, x1_mm, y1_mm, offset_mm, .. } => {
                extend(*x0_mm, *y0_mm);
                extend(*x1_mm, *y1_mm);
                let (dx, dy) = (*x1_mm - *x0_mm, *y1_mm - *y0_mm);
                let len = dx.hypot(dy);
                if len > 1e-9 {
                    let (nx, ny) = (-dy / len, dx / len);
                    extend(*x0_mm + nx * *offset_mm, *y0_mm + ny * *offset_mm);
                    extend(*x1_mm + nx * *offset_mm, *y1_mm + ny * *offset_mm);
                }
            }
        }
    }
    if !min_x.is_finite() || !min_y.is_finite() {
        return (0.0, 0.0, 1.0);
    }
    let scale = (((VP_X1 - VP_X0) * 0.85) / (max_x - min_x).max(1.0))
        .min(((VP_Y1 - VP_Y0) * 0.85) / (max_y - min_y).max(1.0))
        .clamp(0.05, 20.0);
    (0.5 * (min_x + max_x), 0.5 * (min_y + max_y), scale)
}

fn write_centerline(svg: &mut String, cx: f64, cy: f64, half: f64) {
    let style = "stroke=\"#444444\" stroke-width=\"0.18\" stroke-dasharray=\"6 1.5 1 1.5\"";
    push_line(svg, &format!("    <line x1=\"{:.3}\" y1=\"{cy:.3}\" x2=\"{:.3}\" y2=\"{cy:.3}\" {style}/>", cx - half, cx + half));
    push_line(svg, &format!("    <line x1=\"{cx:.3}\" y1=\"{:.3}\" x2=\"{cx:.3}\" y2=\"{:.3}\" {style}/>", cy - half, cy + half));
}

fn write_linear_dim(svg: &mut String, vm: &ViewMap, label: &str, p0: (f64, f64), p1: (f64, f64), offset_mm: f64) {
    let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
    let len = dx.hypot(dy);
    if len < 1e-9 {
        return;
    }
    let (nx, ny) = (-dy / len, dx / len);
    let over = 2.0 / vm.scale * if offset_mm >= 0.0 { 1.0 } else { -1.0 };
    let (s0, s1) = (vm.map(p0.0, p0.1), vm.map(p1.0, p1.1));
    let d0 = vm.map(p0.0 + nx * offset_mm, p0.1 + ny * offset_mm);
    let d1 = vm.map(p1.0 + nx * offset_mm, p1.1 + ny * offset_mm);
    let o0 = vm.map(p0.0 + nx * (offset_mm + over), p0.1 + ny * (offset_mm + over));
    let o1 = vm.map(p1.0 + nx * (offset_mm + over), p1.1 + ny * (offset_mm + over));
    push_line(svg, &format!("    <g data-kind=\"linear-dim\" data-label=\"{}\">", escape_xml(label)));
    write_dim_line(svg, s0, o0);
    write_dim_line(svg, s1, o1);
    write_dim_line(svg, d0, d1);
    write_arrow(svg, d0, (d1.0 - d0.0, d1.1 - d0.1));
    write_arrow(svg, d1, (d0.0 - d1.0, d0.1 - d1.1));
    push_line(svg, &format!("      <text x=\"{:.3}\" y=\"{:.3}\" {FONT} text-anchor=\"middle\" fill=\"#111111\">{}</text>", 0.5 * (d0.0 + d1.0), 0.5 * (d0.1 + d1.1) - 1.5, escape_xml(label)));
    push_line(svg, "    </g>");
}

fn write_dia_dim(svg: &mut String, cx: f64, cy: f64, sr: f64, label: &str) {
    let (dx, dy) = (core::f64::consts::FRAC_1_SQRT_2, -core::f64::consts::FRAC_1_SQRT_2);
    let (p, l) = ((cx + sr * dx, cy + sr * dy), (cx + (sr + 8.0) * dx, cy + (sr + 8.0) * dy));
    push_line(svg, &format!("    <g data-kind=\"dia-dim\" data-label=\"{}\">", escape_xml(label)));
    write_dim_line(svg, p, l);
    write_dim_line(svg, l, (l.0 + 12.0, l.1));
    write_arrow(svg, p, (l.0 - p.0, l.1 - p.1));
    push_line(svg, &format!("      <text x=\"{:.3}\" y=\"{:.3}\" {FONT} fill=\"#111111\">{}</text>", l.0 + 1.0, l.1 - 1.2, escape_xml(label)));
    push_line(svg, "    </g>");
}

fn write_arrow(svg: &mut String, tip: (f64, f64), dir: (f64, f64)) {
    let len = dir.0.hypot(dir.1);
    if len < 1e-9 {
        return;
    }
    let (ux, uy) = (dir.0 / len, dir.1 / len);
    let (bx, by) = (tip.0 + ux * 2.8, tip.1 + uy * 2.8);
    let (wx, wy) = (-uy * 0.7, ux * 0.7);
    push_line(svg, &format!("      <polygon points=\"{:.3},{:.3} {:.3},{:.3} {:.3},{:.3}\" fill=\"#222222\"/>", tip.0, tip.1, bx + wx, by + wy, bx - wx, by - wy));
}

fn write_title_block(svg: &mut String, spec: &Draft2DSheetSpec, scale: f64, is_tcvn: bool) {
    let (x0, y0) = (410.0 - TB_W, 287.0 - TB_H);
    let scale_text = fmt_dim(scale, is_tcvn);
    push_line(svg, "  <g id=\"title-block\">");
    push_line(svg, &format!("    <rect x=\"{x0:.1}\" y=\"{y0:.1}\" width=\"{TB_W:.1}\" height=\"{TB_H:.1}\" fill=\"#ffffff\" stroke=\"#000000\" stroke-width=\"0.55\"/>"));
    push_line(svg, &format!("    <line x1=\"{x0:.1}\" y1=\"{:.1}\" x2=\"410.0\" y2=\"{:.1}\" stroke=\"#000000\" stroke-width=\"0.25\"/>", y0 + 16.0, y0 + 16.0));
    push_line(svg, &format!("    <line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"287.0\" stroke=\"#000000\" stroke-width=\"0.25\"/>", x0 + 110.0, y0 + 16.0, x0 + 110.0));
    push_line(svg, &format!("    <text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"5.0\" font-weight=\"bold\" fill=\"#000000\">{}</text>", x0 + 4.0, y0 + 10.5, escape_xml(&spec.title)));
    push_line(svg, &format!("    <text x=\"{:.1}\" y=\"{:.1}\" {FONT} fill=\"#222222\">ID: {}</text>", x0 + 4.0, y0 + 25.5, escape_xml(&spec.document_id)));
    push_line(svg, &format!("    <text x=\"{:.1}\" y=\"{:.1}\" {FONT} fill=\"#222222\">{} | Scale {scale_text}:1</text>", x0 + 114.0, y0 + 25.5, escape_xml(&spec.standard)));
    push_line(svg, "  </g>");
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
