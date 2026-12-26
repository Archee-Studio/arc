use arc_design::Library;

use super::{PURE_CAD_KEYS, digests, digests_for_source, is_pure_cad_key};

fn base_source(cad_block: &str, dossier_block: &str) -> String {
    format!(
        "arc 0.1.0\n\npart plate {{\n  in w = 100 mm\n  in h = 20 mm\n  body = box {{ x = w, y = 50 mm, z = h }}\n{cad_block}{dossier_block}}}\n"
    )
}

#[test]
fn pure_cad_key_list_matches_spec() {
    for key in [
        "standard",
        "defaults",
        "layers",
        "font",
        "views",
        "sections",
        "scale",
        "turn",
        "hidden",
        "dims",
        "sheet",
        "frame",
        "title",
        "tables",
        "notes",
        "parts",
        "limits",
        "details",
        "aux",
        "projection",
        "section_path",
        "open",
        "opens",
        "language",
        "corner",
        "heading",
        "short",
        "roughness",
        "general",
        "edges",
        "half",
        "style",
        "auto",
        "centres",
        "numbers",
        "together",
        "shafts",
        "requirements",
        "sheets",
        "heat",
        "accuracy",
        "shaded",
        "thru",
        "zones",
        "tolerance_table",
        "iso2768",
        "phantom",
        "margins",
        "units",
        "finish",
        "marks",
    ] {
        assert!(is_pure_cad_key(key), "missing pure cad key: {key}");
    }
    assert_eq!(PURE_CAD_KEYS.len(), 51);
    for geo_key in [
        "whole", "thread", "overlap", "circles", "rolling", "medium", "oil", "carries", "machined",
        "kind", "cast", "teeth",
    ] {
        assert!(
            !is_pure_cad_key(geo_key),
            "geo key leaked into pure list: {geo_key}"
        );
    }
}

#[test]
fn editing_sheet_drafting_keys_keeps_geo_identical() {
    let a = digests_for_source(
        "plate.arcl",
        &base_source(
            "  cad = {\n    sheets = [{ name = \"S1\" }],\n    open = [\"front\"],\n    sections = [\"A\"],\n    dims = [\"d1\"],\n    numbers = true,\n    accuracy = \"IT8\",\n    heat = false,\n    parts = true,\n    style = \"iso\",\n    turn = 0 deg,\n    units = \"mm\",\n    finish = \"Ra3.2\"\n  }\n",
            "",
        ),
    );
    let b = digests_for_source(
        "plate.arcl",
        &base_source(
            "  cad = {\n    sheets = [{ name = \"S2\" }],\n    open = [\"top\"],\n    sections = [\"B\"],\n    dims = [\"d2\"],\n    numbers = false,\n    accuracy = \"IT11\",\n    heat = true,\n    parts = false,\n    style = \"din\",\n    turn = 90 deg,\n    units = \"in\",\n    finish = \"Ra1.6\"\n  }\n",
            "",
        ),
    );
    assert_eq!(a.geo, b.geo);
    assert_ne!(a.cad2d, b.cad2d);
}

#[test]
fn editing_rules_needs_and_tests_keeps_geo_and_cad2d_identical() {
    let base = "arc 0.1.0\n\npart plate {\n  in w = 100 mm\n  body = box { x = w, y = 50 mm, z = 20 mm }\n  test w_ok {\n    check w > 10 mm, \"min width\"\n  }\n}\n\nrule wide_enough {\n  for p in plate\n  check p.w > 10 mm\n  say \"too narrow\"\n}\n\nneed min_width {\n  must = \"be wide enough\"\n  given_by = \"person\"\n  verified_by = \"rule\"\n  rule = \"wide_enough\"\n}\n\ntest plate_ok {\n  check 1 == 1, \"positive\"\n}\n";
    let edited = "arc 0.1.0\n\npart plate {\n  in w = 100 mm\n  body = box { x = w, y = 50 mm, z = 20 mm }\n  test w_ok {\n    check w > 20 mm, \"updated width check\"\n  }\n}\n\nrule wide_enough {\n  for p in plate\n  check p.w > 20 mm\n  say \"updated rule message\"\n}\n\nneed min_width {\n  must = \"be at least 20 mm wide\"\n  given_by = \"person\"\n  verified_by = \"rule\"\n  rule = \"wide_enough\"\n}\n\ntest plate_ok {\n  check 2 == 2, \"updated\"\n}\n";
    let removed = "arc 0.1.0\n\npart plate {\n  in w = 100 mm\n  body = box { x = w, y = 50 mm, z = 20 mm }\n}\n";
    for src in [base, edited, removed] {
        let (_, reports) = arc_syntax::parse(&arc_syntax::Source::new("plate.arcl", src));
        assert!(reports.is_empty(), "parse failed: {reports:?}");
    }
    let a = digests_for_source("plate.arcl", base);
    let b = digests_for_source("plate.arcl", edited);
    let c = digests_for_source("plate.arcl", removed);
    assert_eq!(a.geo, b.geo);
    assert_eq!(a.cad2d, b.cad2d);
    assert_ne!(a.dossier, b.dossier);
    assert_eq!(a.geo, c.geo);
    assert_eq!(a.cad2d, c.cad2d);
    assert_ne!(a.dossier, c.dossier);
}

#[test]
fn editing_pure_cad_metadata_keeps_geo_identical() {
    let a = digests_for_source(
        "plate.arcl",
        &base_source(
            "  cad = {\n    notes = [\"Ghi chú ban đầu\"],\n    title = \"Tấm đế\",\n    tables = [{ name = \"A\" }],\n    language = \"vi\",\n    scale = 1,\n    sheet = \"A3\",\n    views = [\"front\", \"top\"],\n    marks = [\"m1\"],\n    standard = \"ISO\",\n    general = \"IT12\",\n    roughness = \"Ra3.2\"\n  }\n",
            "",
        ),
    );
    let b = digests_for_source(
        "plate.arcl",
        &base_source(
            "  cad = {\n    notes = [\"Ghi chú tiếng Việt đã sửa\"],\n    title = \"Tấm đế rev B\",\n    tables = [{ name = \"B\" }],\n    language = \"en\",\n    scale = 0.5,\n    sheet = \"A4\",\n    views = [\"front\", \"left\"],\n    marks = [\"m2\"],\n    standard = \"TCVN\",\n    general = \"IT11\",\n    roughness = \"Ra1.6\"\n  }\n",
            "",
        ),
    );
    assert_eq!(a.geo, b.geo);
    assert_ne!(a.cad2d, b.cad2d);
    assert_ne!(a.dossier, b.dossier);
    assert_eq!(a.geo_hex().len(), 64);
    assert_eq!(a.cad2d_hex().len(), 64);
    assert_eq!(a.dossier_hex().len(), 64);
}

#[test]
fn adding_or_removing_pure_cad_and_dossier_keeps_geo_identical() {
    let bare = digests_for_source("plate.arcl", &base_source("", ""));
    let with_cad = digests_for_source(
        "plate.arcl",
        &base_source(
            "  cad = { notes = [\"Note A\"], title = \"Title A\" }\n",
            "",
        ),
    );
    let with_dossier = digests_for_source(
        "plate.arcl",
        &base_source("", "  dossier = { author = \"Minh\", revision = \"A\" }\n"),
    );
    let with_dossier_b = digests_for_source(
        "plate.arcl",
        &base_source("", "  dossier = { author = \"Lan\", revision = \"B\" }\n"),
    );

    assert_eq!(bare.geo, with_cad.geo);
    assert_ne!(bare.cad2d, with_cad.cad2d);
    assert_ne!(bare.dossier, with_cad.dossier);

    assert_eq!(bare.geo, with_dossier.geo);
    assert_eq!(bare.cad2d, with_dossier.cad2d);
    assert_ne!(bare.dossier, with_dossier.dossier);

    assert_eq!(with_dossier.geo, with_dossier_b.geo);
    assert_eq!(with_dossier.cad2d, with_dossier_b.cad2d);
    assert_ne!(with_dossier.dossier, with_dossier_b.dossier);
}

#[test]
fn editing_pure_cad_layout_keys_leaves_dossier_unchanged() {
    let a = digests_for_source(
        "plate.arcl",
        &base_source(
            "  cad = { scale = 1, sheet = \"A3\", views = [\"front\"] }\n",
            "",
        ),
    );
    let b = digests_for_source(
        "plate.arcl",
        &base_source(
            "  cad = { scale = 0.5, sheet = \"A4\", views = [\"top\"] }\n",
            "",
        ),
    );
    assert_eq!(a.geo, b.geo);
    assert_ne!(a.cad2d, b.cad2d);
    assert_eq!(a.dossier, b.dossier);
}

#[test]
fn mixed_cad_record_separates_pure_and_geo_keys() {
    let a = digests_for_source(
        "plate.arcl",
        &base_source("  cad = { notes = [\"A\"], whole = true }\n", ""),
    );
    let b = digests_for_source(
        "plate.arcl",
        &base_source("  cad = { notes = [\"B\"], whole = true }\n", ""),
    );
    let c = digests_for_source(
        "plate.arcl",
        &base_source("  cad = { notes = [\"A\"], whole = false }\n", ""),
    );
    assert_eq!(a.geo, b.geo);
    assert_ne!(a.cad2d, b.cad2d);
    assert_ne!(a.geo, c.geo);
    assert_ne!(a.cad2d, c.cad2d);
    assert_ne!(a.dossier, c.dossier);
}

#[test]
fn nested_cad_thread_changes_geo_while_nested_notes_do_not() {
    let a = digests_for_source(
        "p.arcl",
        "arc 0.1.0\n\npart p {\n  cut bore = cylinder { d = 20 mm, length = 10 mm, cad = { thread = { size = \"M20\", pitch = 2 mm }, notes = [\"old\"] } }\n}\n",
    );
    let note_edit = digests_for_source(
        "p.arcl",
        "arc 0.1.0\n\npart p {\n  cut bore = cylinder { d = 20 mm, length = 10 mm, cad = { thread = { size = \"M20\", pitch = 2 mm }, notes = [\"new\"] } }\n}\n",
    );
    let thread_edit = digests_for_source(
        "p.arcl",
        "arc 0.1.0\n\npart p {\n  cut bore = cylinder { d = 20 mm, length = 10 mm, cad = { thread = { size = \"M24\", pitch = 3 mm }, notes = [\"old\"] } }\n}\n",
    );
    assert_eq!(a.geo, note_edit.geo);
    assert_ne!(a.cad2d, note_edit.cad2d);
    assert_ne!(a.geo, thread_edit.geo);
}

#[test]
fn editing_geometry_param_material_cut_join_or_check_changes_geo() {
    let base = digests_for_source(
        "asm.arcl",
        "arc 0.1.0\n\npart bar {\n  in l = 80 mm\n  material = \"steel\"\n  body = box { x = l, y = 20 mm, z = 10 mm }\n  check l > 10 mm\n}\npart top {\n  body = box { x = 20 mm, y = 20 mm, z = 5 mm }\n}\npart asm {\n  a = bar\n  b = top\n  join b on a { at = 10 mm }\n}\n",
    );
    let dim_edit = digests_for_source(
        "asm.arcl",
        "arc 0.1.0\n\npart bar {\n  in l = 90 mm\n  material = \"steel\"\n  body = box { x = l, y = 20 mm, z = 10 mm }\n  check l > 10 mm\n}\npart top {\n  body = box { x = 20 mm, y = 20 mm, z = 5 mm }\n}\npart asm {\n  a = bar\n  b = top\n  join b on a { at = 10 mm }\n}\n",
    );
    let mat_edit = digests_for_source(
        "asm.arcl",
        "arc 0.1.0\n\npart bar {\n  in l = 80 mm\n  material = \"aluminum\"\n  body = box { x = l, y = 20 mm, z = 10 mm }\n  check l > 10 mm\n}\npart top {\n  body = box { x = 20 mm, y = 20 mm, z = 5 mm }\n}\npart asm {\n  a = bar\n  b = top\n  join b on a { at = 10 mm }\n}\n",
    );
    let join_edit = digests_for_source(
        "asm.arcl",
        "arc 0.1.0\n\npart bar {\n  in l = 80 mm\n  material = \"steel\"\n  body = box { x = l, y = 20 mm, z = 10 mm }\n  check l > 10 mm\n}\npart top {\n  body = box { x = 20 mm, y = 20 mm, z = 5 mm }\n}\npart asm {\n  a = bar\n  b = top\n  join b on a { at = 15 mm }\n}\n",
    );
    let check_edit = digests_for_source(
        "asm.arcl",
        "arc 0.1.0\n\npart bar {\n  in l = 80 mm\n  material = \"steel\"\n  body = box { x = l, y = 20 mm, z = 10 mm }\n  check l > 20 mm\n}\npart top {\n  body = box { x = 20 mm, y = 20 mm, z = 5 mm }\n}\npart asm {\n  a = bar\n  b = top\n  join b on a { at = 10 mm }\n}\n",
    );

    assert_ne!(base.geo, dim_edit.geo);
    assert_ne!(base.geo, mat_edit.geo);
    assert_ne!(base.geo, join_edit.geo);
    assert_ne!(base.geo, check_edit.geo);
}

#[test]
fn formatting_comments_and_member_order_keep_all_digests_identical() {
    let a = digests_for_source(
        "plate.arcl",
        "arc 0.1.0\n\npart plate {\n  in w = 100 mm\n  in h = 20 mm\n  cad = { title = \"T\", notes = [\"N\"] }\n}\n",
    );
    let b = digests_for_source(
        "plate.arcl",
        "arc 0.1.0\n\npart plate {\n  cad = { notes = [\"N\"], title = \"T\" }\n  in h = 20 mm\n  in w = 100 mm\n\n}\n",
    );
    assert_eq!(a, b);
}

#[test]
fn editing_included_geometry_module_changes_geo() {
    let load = |dep_text: &str| {
        let main = "arc 0.1.0\n\nuse dep\npart asm {\n  d = sub\n}\n".to_owned();
        let dep = format!("arc 0.1.0\n\n{dep_text}");
        Library::load("main.arcl", &|name| match name {
            "main.arcl" => Some(main.clone()),
            "dep.arcl" => Some(dep.clone()),
            _ => None,
        })
        .unwrap_or_else(|err| panic!("library loads: {err:?}"))
    };
    let a = digests(&load(
        "part sub {\n  in r = 10 mm\n  cad = { notes = [\"v1\"] }\n}\n",
    ));
    let note_edit = digests(&load(
        "part sub {\n  in r = 10 mm\n  cad = { notes = [\"v2\"] }\n}\n",
    ));
    let geo_edit = digests(&load(
        "part sub {\n  in r = 12 mm\n  cad = { notes = [\"v1\"] }\n}\n",
    ));

    assert_eq!(a.geo, note_edit.geo);
    assert_ne!(a.cad2d, note_edit.cad2d);
    assert_ne!(a.geo, geo_edit.geo);
}

#[test]
fn when_block_with_only_pure_cad_does_not_affect_geo() {
    let base = digests_for_source("plate.arcl", &base_source("", ""));
    let with_when = digests_for_source(
        "plate.arcl",
        &base_source(
            "  when w > 10 mm {\n    cad = { notes = [\"Wide\"] }\n  }\n",
            "",
        ),
    );
    let with_when_b = digests_for_source(
        "plate.arcl",
        &base_source(
            "  when w > 50 mm {\n    cad = { notes = [\"Wider\"] }\n  }\n",
            "",
        ),
    );
    assert_eq!(base.geo, with_when.geo);
    assert_eq!(base.geo, with_when_b.geo);
    assert_ne!(with_when.cad2d, with_when_b.cad2d);
}

#[test]
fn spread_cad_keeps_notes_out_of_geo_and_keeps_spread_in_geo() {
    let a = digests_for_source(
        "plate.arcl",
        "arc 0.1.0\n\npart plate {\n  in flag = true\n  base = { whole = flag }\n  cad = { ..base, notes = [\"v1\"] }\n}\n",
    );
    let note_edit = digests_for_source(
        "plate.arcl",
        "arc 0.1.0\n\npart plate {\n  in flag = true\n  base = { whole = flag }\n  cad = { ..base, notes = [\"v2\"] }\n}\n",
    );
    let base_edit = digests_for_source(
        "plate.arcl",
        "arc 0.1.0\n\npart plate {\n  in flag = false\n  base = { whole = flag }\n  cad = { ..base, notes = [\"v1\"] }\n}\n",
    );
    assert_eq!(a.geo, note_edit.geo);
    assert_ne!(a.cad2d, note_edit.cad2d);
    assert_ne!(a.geo, base_edit.geo);
}

#[test]
fn unparseable_source_falls_back_to_raw_bytes() {
    let a = digests_for_source("bad.arcl", "part bad { in x = ");
    let b = digests_for_source("bad.arcl", "part bad { in y = ");
    assert_ne!(a.geo, b.geo);
    assert_ne!(a.cad2d, b.cad2d);
    assert_ne!(a.dossier, b.dossier);
}
