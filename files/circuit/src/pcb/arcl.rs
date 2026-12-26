use std::fmt::Write as _;

use arc_syntax::Lines as _;

use super::{EnclosureOpts, PcbEdge, PcbSide, PcbSpec};

fn sanitize_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().max(4));
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        return "pcb".to_owned();
    }
    if trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("p_{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

fn emit_port_cutouts(out: &mut String, board: &PcbSpec, opts: &EnclosureOpts) {
    for (idx, port) in board.ports.iter().enumerate() {
        let pname = sanitize_ident(&port.name);
        let id = format!("port_{idx}_{pname}");
        let cut_w = (port.width_mm + 2.0 * opts.port_margin_mm).max(2.0);
        let cut_h = (port.height_mm + 2.0 * opts.port_margin_mm).max(2.0);
        let z_from_bottom =
            opts.wall_mm + opts.standoff_h_mm + board.thickness_mm + port.z_offset_mm;
        let z_center = z_from_bottom + 0.5 * port.height_mm;
        let wall_depth = opts.wall_mm + 1.0;

        match port.edge {
            PcbEdge::West | PcbEdge::East => {
                let face = if port.edge == PcbEdge::West {
                    "outer.start"
                } else {
                    "outer.end"
                };
                out.line(format_args!(
                    "  cut {id} = block {{ length = {wall_depth:.3} mm, width = {cut_w:.3} mm, height = {cut_h:.3} mm }}"
                ));
                out.line(format_args!(
                    "  join {id} in {face} {{ at = {:.3} mm - board_h / 2, across = outer_z / 2 - {z_center:.3} mm }}",
                    port.offset_mm
                ));
            }
            PcbEdge::South | PcbEdge::North => {
                let face = if port.edge == PcbEdge::South {
                    "outer.front"
                } else {
                    "outer.back"
                };
                out.line(format_args!(
                    "  cut {id} = block {{ length = {cut_w:.3} mm, width = {wall_depth:.3} mm, height = {cut_h:.3} mm }}"
                ));
                out.line(format_args!(
                    "  join {id} in {face} {{ at = wall_mm + clearance_mm + {:.3} mm, across = outer_z / 2 - {z_center:.3} mm }}",
                    port.offset_mm
                ));
            }
        }
    }
}

fn emit_thermal_vents(out: &mut String, board: &PcbSpec, opts: &EnclosureOpts) {
    for (idx, zone) in board.thermal_zones.iter().enumerate() {
        let zname = sanitize_ident(&zone.name);
        let id = format!("vent_{idx}_{zname}");
        let vw = (zone.width_mm * 0.6).clamp(4.0, board.width_mm * 0.5);
        let vh = (zone.height_mm * 0.6).clamp(4.0, board.height_mm * 0.5);
        let depth = opts.wall_mm + 1.0;
        out.line(format_args!(
            "  cut {id} = block {{ length = {vw:.3} mm, width = {vh:.3} mm, height = {depth:.3} mm }}"
        ));
        out.line(format_args!(
            "  join {id} in outer.bottom {{ at = wall_mm + clearance_mm + {:.3} mm, across = board_h / 2 - {:.3} mm }}",
            zone.x_mm, zone.y_mm
        ));
    }
}

fn emit_eda_block(out: &mut String, board: &PcbSpec) {
    let [ox, oy] = board.origin_mm;
    out.push_str("  eda = {\n");
    let total_power: f64 = board.thermal_zones.iter().map(|z| z.power_w).sum();
    if total_power > 0.0 {
        let max_t = board
            .thermal_zones
            .iter()
            .map(|z| z.max_temp_c)
            .fold(85.0_f64, f64::min);
        out.push_str("    thermal = {\n");
        out.push_str("      id = \"pcb_thermal\",\n");
        out.push_str("      board_width_mm = board_w,\n");
        out.push_str("      board_height_mm = board_h,\n");
        out.line(format_args!("      power_w = {total_power:.3},"));
        out.line(format_args!("      max_board_c = {max_t:.1},"));
        out.push_str("      max_flux_w_cm2 = 0.5\n    },\n");
    }
    out.push_str("    board = {\n");
    out.push_str("      width_mm = board_w,\n");
    out.push_str("      height_mm = board_h,\n");
    out.push_str("      thickness_mm = board_t,\n");
    out.push_str("      origin_mm = [0 mm, 0 mm],\n");
    out.push_str("      mount_holes = [");
    for (idx, h) in board.mounting_holes.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let lx = h.x_mm - ox;
        let ly = h.y_mm - oy;
        write!(out, "[{lx:.3} mm, {ly:.3} mm, {:.3} mm]", h.drill_mm).unwrap_or(());
    }
    out.push_str("],\n      keepouts = [");
    for (idx, k) in board.keepouts.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let x0 = (k.x_mm - 0.5 * k.width_mm).max(0.0);
        let y0 = (k.y_mm - 0.5 * k.height_mm).max(0.0);
        let x1 = (k.x_mm + 0.5 * k.width_mm).min(board.width_mm);
        let y1 = (k.y_mm + 0.5 * k.height_mm).min(board.height_mm);
        let (z0, z1) = match k.side {
            PcbSide::Top => (board.thickness_mm, board.thickness_mm + k.z_height_mm),
            PcbSide::Bottom => (-k.z_height_mm, 0.0),
        };
        let kname = sanitize_ident(&k.name);
        write!(
            out,
            "{{ name = \"{kname}\", min_mm = [{x0:.3} mm, {y0:.3} mm, {z0:.3} mm], max_mm = [{x1:.3} mm, {y1:.3} mm, {z1:.3} mm] }}"
        )
        .unwrap_or(());
    }
    out.push_str("]\n    },\n    enclosure = {\n");
    out.push_str("      inner_min_mm = [-clearance_mm, -clearance_mm, -standoff_h_mm],\n");
    out.push_str("      inner_max_mm = [board_w + clearance_mm, board_h + clearance_mm, board_t + tallest_comp_mm + lid_clearance_mm],\n");
    out.push_str("      min_clearance_mm = 0.5 mm,\n");
    out.push_str("      keepout_clearance_mm = 0.5 mm\n    }\n  }\n");
}

#[must_use]
pub fn generate_enclosure_arcl(board: &PcbSpec, opts: &EnclosureOpts) -> String {
    let part_prefix = sanitize_ident(&board.name);
    let mut out = String::with_capacity(2048);
    out.push_str("arc 0.1.0\n\npart standoff_boss {\n");
    out.push_str("  in od: length\n  in drill: length\n  in h: length\n");
    out.line(format_args!("  material = \"{}\"", opts.material));
    out.push_str("  body = tube { d = od, bore = drill, length = h }\n}\n\n");

    out.push_str("part enclosure_shell {\n");
    out.push_str("  in wall_mm: length\n  in clearance_mm: length\n");
    out.push_str("  in standoff_h_mm: length\n  in lid_clearance_mm: length\n");
    out.push_str("  in board_w: length\n  in board_h: length\n");
    out.push_str("  in board_t: length\n  in tallest_comp_mm: length\n");
    out.line(format_args!("  material = \"{}\"", opts.material));
    out.push_str("  inner_w = board_w + 2 * clearance_mm\n");
    out.push_str("  inner_h = board_h + 2 * clearance_mm\n");
    out.push_str("  inner_z = standoff_h_mm + board_t + tallest_comp_mm + lid_clearance_mm\n");
    out.push_str("  outer_w = inner_w + 2 * wall_mm\n");
    out.push_str("  outer_h = inner_h + 2 * wall_mm\n");
    out.push_str("  outer_z = inner_z + wall_mm\n");
    out.push_str("  outer = block { length = outer_w, width = outer_h, height = outer_z }\n");
    out.push_str("  cut cavity = block { length = inner_w, width = inner_h, height = inner_z }\n");
    out.push_str("  join cavity in outer.top { centred = true }\n");
    emit_port_cutouts(&mut out, board, opts);
    emit_thermal_vents(&mut out, board, opts);
    out.push_str("}\n\n");

    out.line(format_args!("part {part_prefix}_enclosure {{"));
    out.line(format_args!("  in wall_mm = {:.3} mm", opts.wall_mm));
    out.line(format_args!(
        "  in clearance_mm = {:.3} mm",
        opts.clearance_mm
    ));
    out.line(format_args!(
        "  in standoff_h_mm = {:.3} mm",
        opts.standoff_h_mm
    ));
    out.line(format_args!(
        "  in lid_clearance_mm = {:.3} mm",
        opts.lid_clearance_mm
    ));
    out.line(format_args!("  in board_w = {:.3} mm", board.width_mm));
    out.line(format_args!("  in board_h = {:.3} mm", board.height_mm));
    out.line(format_args!("  in board_t = {:.3} mm", board.thickness_mm));
    out.line(format_args!(
        "  in tallest_comp_mm = {:.3} mm",
        board.tallest_component_mm
    ));
    out.line(format_args!("  material = \"{}\"", opts.material));
    out.push_str("  inner_z = standoff_h_mm + board_t + tallest_comp_mm + lid_clearance_mm\n");
    out.push_str("  shell = enclosure_shell {\n    wall_mm = wall_mm,\n    clearance_mm = clearance_mm,\n    standoff_h_mm = standoff_h_mm,\n    lid_clearance_mm = lid_clearance_mm,\n    board_w = board_w,\n    board_h = board_h,\n    board_t = board_t,\n    tallest_comp_mm = tallest_comp_mm\n  }\n");

    let [ox, oy] = board.origin_mm;
    for (idx, hole) in board.mounting_holes.iter().enumerate() {
        let lx = hole.x_mm - ox;
        let ly = hole.y_mm - oy;
        let od = hole
            .pad_mm
            .unwrap_or(hole.drill_mm + 3.0)
            .max(hole.drill_mm + 2.0);
        out.line(format_args!(
            "  standoff_{idx} = standoff_boss {{ od = {od:.3} mm, drill = {:.3} mm, h = standoff_h_mm }}",
            hole.drill_mm
        ));
        out.line(format_args!(
            "  join standoff_{idx} in shell.outer.bottom {{ at = wall_mm + clearance_mm + {lx:.3} mm, across = board_h / 2 - {ly:.3} mm, lift = -wall_mm }}"
        ));
    }

    out.push_str("  check inner_z >= standoff_h_mm + board_t + tallest_comp_mm + 0.5 mm, \"board-to-lid height clearance\"\n");
    out.push_str("  check wall_mm >= 1.5 mm, \"minimum enclosure wall thickness\"\n");
    for (idx, hole) in board.mounting_holes.iter().enumerate() {
        let lx = hole.x_mm - ox;
        let ly = hole.y_mm - oy;
        let r = 0.5 * hole.drill_mm;
        out.line(format_args!(
            "  check board_w >= {lx:.3} mm + {r:.3} mm, \"mount hole {idx} X inside board\""
        ));
        out.line(format_args!(
            "  check board_h >= {ly:.3} mm + {r:.3} mm, \"mount hole {idx} Y inside board\""
        ));
    }

    emit_eda_block(&mut out, board);
    out.push_str("}\n");
    out
}
