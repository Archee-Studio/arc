use arc_design::Design;
use arc_solid::{Body, Box3};
use arc_syntax::Lines as _;
use serde::Serialize;

use super::body_items;
use super::{Output, View};
use crate::Outcome;

const CANVAS_W: usize = 80;
const CANVAS_H: usize = 28;
const RULER_LEFT: usize = 7;
const PLOT_W: usize = CANVAS_W - RULER_LEFT - 1;
const PLOT_H: usize = CANVAS_H - 3;
const LEGEND_CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

#[derive(Clone, Debug, Serialize)]
struct AsciiLegend {
    symbol: char,
    name: String,
    u_mm: [f64; 2],
    v_mm: [f64; 2],
    floating: bool,
}

#[derive(Clone, Debug, Serialize)]
struct AsciiOutput {
    view: String,
    axes: [String; 2],
    u_range_mm: [f64; 2],
    v_range_mm: [f64; 2],
    canvas: String,
    legend: Vec<AsciiLegend>,
}

fn project(view: View, b: Box3) -> ([f64; 2], [f64; 2]) {
    match view {
        View::Front => ([b.low.x, b.high.x], [b.low.z, b.high.z]),
        View::Left => ([b.low.y, b.high.y], [b.low.z, b.high.z]),
        View::Top => ([b.low.x, b.high.x], [b.low.y, b.high.y]),
    }
}

fn view_meta(view: View) -> (&'static str, &'static str, &'static str) {
    match view {
        View::Front => ("front", "X", "Z"),
        View::Left => ("left", "Y", "Z"),
        View::Top => ("top", "X", "Y"),
    }
}

fn aabb_gap(a: Box3, b: Box3) -> f64 {
    let dx = (a.low.x - b.high.x).max(b.low.x - a.high.x).max(0.0);
    let dy = (a.low.y - b.high.y).max(b.low.y - a.high.y).max(0.0);
    let dz = (a.low.z - b.high.z).max(b.low.z - a.high.z).max(0.0);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn scaled_index(t: f64, max: usize) -> usize {
    let clamped = t.clamp(0.0, 1.0);
    let mut best = 0_usize;
    let max_f = f64::from(u32::try_from(max).unwrap_or(u32::MAX));
    let target = clamped * max_f;
    for i in 0..=max {
        let i_f = f64::from(u32::try_from(i).unwrap_or(u32::MAX));
        if (i_f - target).abs() <= 0.5 {
            best = i;
            break;
        }
        best = i;
    }
    best
}

fn to_col(val: f64, lo: f64, span: f64) -> usize {
    scaled_index((val - lo) / span, PLOT_W.saturating_sub(1))
}

fn to_row(val: f64, lo: f64, span: f64) -> usize {
    let max_y = PLOT_H.saturating_sub(1);
    max_y.saturating_sub(scaled_index((val - lo) / span, max_y))
}

fn set_cell(grid: &mut [Vec<char>], row: usize, col: usize, ch: char) {
    if let Some(line) = grid.get_mut(row)
        && let Some(cell) = line.get_mut(col)
    {
        *cell = ch;
    }
}

fn put_str(line: &mut [char], col: usize, text: &str) {
    for (offset, ch) in text.chars().enumerate() {
        if let Some(cell) = line.get_mut(col + offset) {
            *cell = ch;
        }
    }
}

fn build_ascii(items: &[(String, Box3, Option<String>)], view: View) -> AsciiOutput {
    let (view_name, u_axis, v_axis) = view_meta(view);
    if items.is_empty() {
        return AsciiOutput {
            view: view_name.to_owned(),
            axes: [u_axis.to_owned(), v_axis.to_owned()],
            u_range_mm: [0.0, 0.0],
            v_range_mm: [0.0, 0.0],
            canvas: "(no solids)\n".to_owned(),
            legend: Vec::new(),
        };
    }

    let mut u_min = f64::INFINITY;
    let mut u_max = f64::NEG_INFINITY;
    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;
    for (_, b, _) in items {
        let ([u0, u1], [v0, v1]) = project(view, *b);
        u_min = u_min.min(u0);
        u_max = u_max.max(u1);
        v_min = v_min.min(v0);
        v_max = v_max.max(v1);
    }
    let u_pad = ((u_max - u_min) * 0.05).max(1.0);
    let v_pad = ((v_max - v_min) * 0.05).max(1.0);
    u_min -= u_pad;
    u_max += u_pad;
    v_min -= v_pad;
    v_max += v_pad;
    let u_span = (u_max - u_min).max(1e-6);
    let v_span = (v_max - v_min).max(1e-6);

    let mut plot = vec![vec![' '; PLOT_W]; PLOT_H];

    if u_min <= 0.0 && u_max >= 0.0 {
        let c = to_col(0.0, u_min, u_span);
        for r in 0..PLOT_H {
            set_cell(&mut plot, r, c, ':');
        }
    }
    if v_min <= 0.0 && v_max >= 0.0 {
        let r = to_row(0.0, v_min, v_span);
        for c in 0..PLOT_W {
            let ch = if plot.get(r).and_then(|l| l.get(c)) == Some(&':') {
                '+'
            } else {
                '.'
            };
            set_cell(&mut plot, r, c, ch);
        }
    }

    let mut legend = Vec::new();
    for (idx, (name, b, _)) in items.iter().enumerate() {
        let sym = char::from(
            LEGEND_CHARS
                .get(idx % LEGEND_CHARS.len())
                .copied()
                .unwrap_or(b'*'),
        );
        let floating = items.len() > 1
            && items
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != idx)
                .all(|(_, (_, ob, _))| aabb_gap(*b, *ob) > 0.5);
        let ([u0, u1], [v0, v1]) = project(view, *b);
        let c0 = to_col(u0, u_min, u_span);
        let c1 = to_col(u1, u_min, u_span);
        let r_top = to_row(v1, v_min, v_span);
        let r_bot = to_row(v0, v_min, v_span);
        let (cl, cr) = (c0.min(c1), c0.max(c1));
        let (rt, rb) = (r_top.min(r_bot), r_top.max(r_bot));
        for c in cl..=cr {
            set_cell(&mut plot, rt, c, '-');
            set_cell(&mut plot, rb, c, '-');
        }
        for r in rt..=rb {
            set_cell(&mut plot, r, cl, '|');
            set_cell(&mut plot, r, cr, '|');
        }
        set_cell(&mut plot, rt, cl, '+');
        set_cell(&mut plot, rt, cr, '+');
        set_cell(&mut plot, rb, cl, '+');
        set_cell(&mut plot, rb, cr, '+');
        let rm = usize::midpoint(rt, rb);
        let cm = usize::midpoint(cl, cr);
        set_cell(&mut plot, rm, cm, sym);
        legend.push(AsciiLegend {
            symbol: sym,
            name: name.clone(),
            u_mm: [(u0 * 10.0).round() / 10.0, (u1 * 10.0).round() / 10.0],
            v_mm: [(v0 * 10.0).round() / 10.0, (v1 * 10.0).round() / 10.0],
            floating,
        });
    }

    let mut canvas = String::new();
    for (r, row) in plot.iter().enumerate() {
        let label = if r == 0 {
            format!("{v_max:>6.0}")
        } else if r == PLOT_H / 2 {
            format!("{:>6.0}", f64::midpoint(v_min, v_max))
        } else if r + 1 == PLOT_H {
            format!("{v_min:>6.0}")
        } else {
            "      ".to_owned()
        };
        let row_str: String = row.iter().collect();
        canvas.line(format_args!("{label}|{row_str}"));
    }
    let axis_line = "-".repeat(PLOT_W);
    canvas.line(format_args!("      +{axis_line}"));
    let mut ticks = vec![' '; PLOT_W];
    let left_lbl = format!("{u_min:.0}");
    let mid_lbl = format!("{:.0}", f64::midpoint(u_min, u_max));
    let right_lbl = format!("{u_max:.0} {u_axis} mm");
    put_str(&mut ticks, 0, &left_lbl);
    put_str(&mut ticks, PLOT_W / 2 - mid_lbl.len() / 2, &mid_lbl);
    let right_col = PLOT_W.saturating_sub(right_lbl.len());
    put_str(&mut ticks, right_col, &right_lbl);
    let tick_str: String = ticks.into_iter().collect();
    canvas.line(format_args!("       {tick_str}"));
    canvas.line(format_args!(
        "view: {view_name} ({u_axis} horiz, {v_axis} vert)  {} solids",
        legend.len()
    ));

    AsciiOutput {
        view: view_name.to_owned(),
        axes: [u_axis.to_owned(), v_axis.to_owned()],
        u_range_mm: [(u_min * 10.0).round() / 10.0, (u_max * 10.0).round() / 10.0],
        v_range_mm: [(v_min * 10.0).round() / 10.0, (v_max * 10.0).round() / 10.0],
        canvas,
        legend,
    }
}

pub(super) fn render_items(
    items: &[(String, Box3, Option<String>)],
    view: View,
    output: Output,
) -> Outcome {
    let out = build_ascii(items, view);
    if output == Output::Json {
        let body = serde_json::to_string_pretty(&out).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{body}\n"), true));
    }
    let mut text = out.canvas;
    for item in out.legend.iter().take(24) {
        let flag = if item.floating { " [floating?]" } else { "" };
        text.line(format_args!(
            "  {} = {}  [{:.0}..{:.0}, {:.0}..{:.0}] mm{flag}",
            item.symbol, item.name, item.u_mm[0], item.u_mm[1], item.v_mm[0], item.v_mm[1]
        ));
    }
    if out.legend.len() > 24 {
        text.line(format_args!("  ... and {} more", out.legend.len() - 24));
    }
    Ok((text, true))
}

pub(super) fn render(design: &Design, bodies: &[Body], view: View, output: Output) -> Outcome {
    let items = body_items(design, bodies);
    render_items(&items, view, output)
}
