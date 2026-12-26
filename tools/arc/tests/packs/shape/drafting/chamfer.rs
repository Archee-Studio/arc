use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part thread_line_iso6410 { in view: text
  in d_thick_mm: number
  in crest_root_gap_mm: number
  in crest_style: text
  in root_style: text }
part thread_end_view { in root_arc_deg: number
  in open_gap_deg: number
  in crest_full_circle: flag
  in root_weight: text }
part thread_section_hatch { in sectioned: flag
  in crosses_thin_root: flag
  in stops_at_thick_crest: flag }
part blind_tapped_hole { in thread_depth_mm: number
  in pitch_mm: number
  in drill_cone_deg: number
  in drill_depth_mm: number
  in thread_end_thick_perp: flag }
part din76_runout { in form: text
  in pitch_mm: number
  in x_runout_mm: number
  in a_shoulder_mm: number }
part din76_ext_width { in form: text
  in thread: text
  in g_mm: number }
part din76_ext_core { in thread: text
  in tol_class: text
  in dg_mm: number
  in r_mm: number }
part din76_int_undercut { in form: text
  in thread: text
  in tol_class: text
  in dg_mm: number
  in g_mm: number }
part iso13715_edge { in kind: text
  in lower_mm: number
  in upper_mm: number }
part shaft_chamfer_std { in d_mm: number
  in angle_deg: number
  in c_mm: number
  in r_a_mm: number }
part bearing_seat_chamfer { in r_s_min_mm: number
  in r_a_mm: number
  in h_shoulder_mm: number }
part seal_lead_chamfer { in d2_mm: number
  in angle_deg: number
  in h1_mm: number
  in burr_free: flag }
part din82_knurl { in profile: text
  in d1_mm: number
  in pitch_mm: number
  in d2_mm: number }
part din82_knurl_view { in profile: text
  in outline_weight: text
  in pattern_weight: text
  in pattern_angle_deg: number
  in clipped_to_silhouette: flag }
"#;

#[test]
fn chamfer_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  c1 = thread_line_iso6410 {{ view = "external", d_thick_mm = 0.5, crest_root_gap_mm = 1.2, crest_style = "thick_continuous", root_style = "thin_continuous" }}
  c2 = thread_end_view {{ root_arc_deg = 270, open_gap_deg = 90, crest_full_circle = true, root_weight = "thin" }}
  c3 = thread_section_hatch {{ sectioned = true, crosses_thin_root = true, stops_at_thick_crest = true }}
  c4 = blind_tapped_hole {{ thread_depth_mm = 20, pitch_mm = 1.5, drill_cone_deg = 118, drill_depth_mm = 25, thread_end_thick_perp = true }}
  c5 = din76_runout {{ form = "normal", pitch_mm = 1.5, x_runout_mm = 3.75, a_shoulder_mm = 4.5 }}
  c6 = din76_ext_width {{ form = "A", thread = "M10", g_mm = 5.2 }}
  c7 = din76_ext_core {{ thread = "M10", tol_class = "h13", dg_mm = 7.7, r_mm = 0.8 }}
  c8 = din76_int_undercut {{ form = "C", thread = "M10", tol_class = "H13", dg_mm = 10.5, g_mm = 8.1 }}
  c9 = iso13715_edge {{ kind = "external", lower_mm = -0.5, upper_mm = -0.2 }}
  c10 = shaft_chamfer_std {{ d_mm = 40, angle_deg = 45, c_mm = 1.5, r_a_mm = 0.8 }}
  c11 = bearing_seat_chamfer {{ r_s_min_mm = 1.0, r_a_mm = 0.8, h_shoulder_mm = 3.5 }}
  c12 = seal_lead_chamfer {{ d2_mm = 40, angle_deg = 20, h1_mm = 0.6, burr_free = true }}
  c13 = din82_knurl {{ profile = "RGE", d1_mm = 20.0, pitch_mm = 1.0, d2_mm = 19.33 }}
  c14 = din82_knurl_view {{ profile = "RGE", outline_weight = "thick", pattern_weight = "thin", pattern_angle_deg = 30, clipped_to_silhouette = true }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  c1 = thread_line_iso6410 {{ view = "external", d_thick_mm = 0.5, crest_root_gap_mm = 0.5, crest_style = "thin_continuous", root_style = "thick_continuous" }}
  c2 = thread_end_view {{ root_arc_deg = 360, open_gap_deg = 0, crest_full_circle = true, root_weight = "thick" }}
  c3 = thread_section_hatch {{ sectioned = true, crosses_thin_root = false, stops_at_thick_crest = false }}
  c4 = blind_tapped_hole {{ thread_depth_mm = 20, pitch_mm = 1.5, drill_cone_deg = 90, drill_depth_mm = 21, thread_end_thick_perp = false }}
  c5 = din76_runout {{ form = "normal", pitch_mm = 1.5, x_runout_mm = 2.0, a_shoulder_mm = 2.5 }}
  c6 = din76_ext_width {{ form = "A", thread = "M10", g_mm = 4.0 }}
  c7 = din76_ext_core {{ thread = "M10", tol_class = "h11", dg_mm = 8.0, r_mm = 0.5 }}
  c8 = din76_int_undercut {{ form = "C", thread = "M10", tol_class = "H11", dg_mm = 10.0, g_mm = 6.0 }}
  c9 = iso13715_edge {{ kind = "external", lower_mm = 0.1, upper_mm = 0.3 }}
  c10 = shaft_chamfer_std {{ d_mm = 40, angle_deg = 30, c_mm = 1.0, r_a_mm = 1.5 }}
  c11 = bearing_seat_chamfer {{ r_s_min_mm = 1.0, r_a_mm = 1.5, h_shoulder_mm = 2.0 }}
  c12 = seal_lead_chamfer {{ d2_mm = 40, angle_deg = 45, h1_mm = 0.2, burr_free = false }}
  c13 = din82_knurl {{ profile = "RGE", d1_mm = 20.0, pitch_mm = 1.0, d2_mm = 20.0 }}
  c14 = din82_knurl_view {{ profile = "RGE", outline_weight = "thick", pattern_weight = "thick", pattern_angle_deg = 0, clipped_to_silhouette = false }}
}}"#
    );
    assert_pack(
        "chamfer",
        "std/chamfer.arql",
        &good,
        &bad,
        &[
            "thread_line_weights_iso6410",
            "thread_end_view_root_arc",
            "thread_hatch_stops_at_crest",
            "blind_tapped_hole_cone",
            "din76_thread_runout",
            "din76_external_undercut_width",
            "din76_external_core_radius",
            "din76_internal_undercut",
            "iso13715_undefined_edge",
            "standard_chamfer_by_shaft",
            "bearing_seat_fillet_shoulder",
            "seal_lead_in_chamfer",
            "din82_knurl_blank_dia",
            "din82_knurl_drafting",
        ],
    );
}
