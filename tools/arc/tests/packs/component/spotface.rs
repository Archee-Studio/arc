use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part counterbore_din974 { in thread: text
  in d2_cb_mm: number }
part counterbore_depth { in thread: text
  in t1_cb_mm: number }
part spotface_din974_2 { in thread: text
  in washer_od_mm: number
  in d_sf_mm: number }
part cast_spotface_depth { in depth_mm: number
  in clears_draft_scale: flag }
part spotface_wall_land { in fillet_to_rim_mm: number }
part flange_under_seat { in d_bolt_mm: number
  in t_remaining_mm: number
  in cast_iron: flag }
part iso273_clearance { in thread: text
  in d_hole_mm: number }
"#;

#[test]
fn spotface_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  s1 = counterbore_din974 {{ thread = "M10", d2_cb_mm = 18.0 }}
  s2 = counterbore_depth {{ thread = "M10", t1_cb_mm = 10.6 }}
  s3 = spotface_din974_2 {{ thread = "M10", washer_od_mm = 20.0, d_sf_mm = 23.0 }}
  s4 = cast_spotface_depth {{ depth_mm = 2.0, clears_draft_scale = true }}
  s5 = spotface_wall_land {{ fillet_to_rim_mm = 2.5 }}
  s6 = flange_under_seat {{ d_bolt_mm = 10, t_remaining_mm = 11, cast_iron = true }}
  s7 = iso273_clearance {{ thread = "M10", d_hole_mm = 11.0 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  s1 = counterbore_din974 {{ thread = "M10", d2_cb_mm = 16.0 }}
  s2 = counterbore_depth {{ thread = "M10", t1_cb_mm = 9.0 }}
  s3 = spotface_din974_2 {{ thread = "M10", washer_od_mm = 20.0, d_sf_mm = 21.0 }}
  s4 = cast_spotface_depth {{ depth_mm = 0.5, clears_draft_scale = false }}
  s5 = spotface_wall_land {{ fillet_to_rim_mm = 0.5 }}
  s6 = flange_under_seat {{ d_bolt_mm = 10, t_remaining_mm = 8, cast_iron = true }}
  s7 = iso273_clearance {{ thread = "M10", d_hole_mm = 10.5 }}
}}"#
    );
    assert_pack(
        "spotface",
        "std/spotface.arql",
        &good,
        &bad,
        &[
            "counterbore_dia_din974_1",
            "counterbore_depth_din974_1",
            "spotface_dia_din974_2",
            "spotface_cast_depth",
            "spotface_fillet_land",
            "spotface_remaining_flange",
            "clearance_hole_iso273",
        ],
    );
}
