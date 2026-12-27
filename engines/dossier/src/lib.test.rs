#![cfg(test)]

use arc_design::Library;

use super::graph::Graph;
use super::head::Heads;
use super::page::{qualified, titles};
use super::piece::{Piece, Run};
use super::speech::Speech;
use super::{Inputs, Sheets, judge, paper};

fn build(main: &str, std_parts: &[(&str, &str)]) -> arc_design::Design {
    let library = Library::load("rig.arcl", &|path| {
        if path == "rig.arcl" {
            return Some(main.to_owned());
        }
        std_parts
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, text)| (*text).to_owned())
    })
    .unwrap();
    arc_design::design(&library, Some("rig")).unwrap().0
}

fn empty_inputs(design: &arc_design::Design) -> Inputs<'_> {
    static SHEETS: Sheets = Sheets {
        made: Vec::new(),
        bought: Vec::new(),
    };
    Inputs {
        file: "rig.arcl",
        design,
        bodies: &[],
        sheets: &SHEETS,
        studies: &[],
        open: &[],
        faults: &[],
        views: &[],
    }
}

#[test]
fn fast_stage_precedes_slow_stage_without_dag_edge() {
    let src = r#"arc 0.1.0

part stage {
  about = "reduction stage"
  in speed: rate
  in torque: torque
  in limit: stress
  stress = torque / (1000 mm^3)
  check stress <= limit, "stress is too high"
}

part rig {
  slow = stage { speed = 200 rpm, torque = 300 Nm, limit = 500 MPa }
  fast = stage { speed = 1200 rpm, torque = 50 Nm, limit = 500 MPa }
  out_power = 10 kW
  check out_power <= 20 kW, "power fits"
}
"#;
    let design = build(src, &[]);
    let speech = Speech::of(&design.root);
    let graph = Graph::new(&design);
    let rows = judge::rows(&design, &graph, speech);
    let heads = Heads::of(&design.root, &graph, &rows);
    let paths: Vec<&str> = heads.all.iter().map(|h| h.node.path.as_str()).collect();
    let fast_at = paths.iter().position(|p| *p == "rig.fast").unwrap();
    let slow_at = paths.iter().position(|p| *p == "rig.slow").unwrap();
    let root_at = paths.iter().position(|p| *p == "rig").unwrap();
    assert!(fast_at < slow_at, "expected fast before slow: {paths:?}");
    assert!(slow_at < root_at, "expected root last: {paths:?}");
}

#[test]
fn single_consumer_helper_folds_into_owner() {
    let std_helper = r#"arc 0.1.0

part factor_calc {
  about = "duty factor helper"
  in load: torque
  scale = load * 1.25
  check scale > 0 Nm, "positive scale"
}
"#;
    let main = r#"arc 0.1.0

use std/factor

part owner {
  about = "primary stage"
  in scaled: torque
  in limit: stress
  stress = scaled / (2000 mm^3)
  check stress <= limit, "stage holds"
}

part rig {
  helper = factor_calc { load = 80 Nm }
  stage = owner { scaled = helper.scale, limit = 200 MPa }
}
"#;
    let design = build(main, &[("std/factor.arcl", std_helper)]);
    let speech = Speech::of(&design.root);
    let graph = Graph::new(&design);
    let rows = judge::rows(&design, &graph, speech);
    let heads = Heads::of(&design.root, &graph, &rows);
    assert!(
        heads.all.iter().all(|h| h.node.path != "rig.helper"),
        "helper should fold: {:?}",
        heads.all.iter().map(|h| &h.node.path).collect::<Vec<_>>()
    );
    let owner_idx = heads
        .all
        .iter()
        .position(|h| h.node.path == "rig.stage")
        .unwrap();
    assert!(
        heads.all[owner_idx]
            .helpers
            .iter()
            .any(|n| n.path == "rig.helper"),
        "helper should sit inside owner.helpers"
    );
    assert_eq!(heads.home("rig.helper"), Some(owner_idx));
    let doc = paper(&empty_inputs(&design));
    let sections: Vec<&str> = doc
        .pieces
        .iter()
        .filter_map(|piece| match piece {
            Piece::Section(_, title) => Some(title.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        sections.iter().any(|title| title.contains("Duty factor")),
        "expected folded helper section in {sections:?}"
    );
}

#[test]
fn repeated_leaf_parts_collapse_into_one_summary_table() {
    let std_pin = r#"arc 0.1.0

part dowel_pin {
  in label: text
  in d: length
  in length: length
  name = label
  cad = { why = "locates the cover" }
  body = cylinder { d = d, length = length }
}
"#;
    let main = r#"arc 0.1.0

use std/dowel

part body_shell {
  cad = { kind = "cast" }
  name = "Shell"
  block_body = block { length = 60 mm, width = 60 mm, height = 30 mm }
}

part rig {
  shell = body_shell {}
  pin_a = dowel_pin { label = "Pin A", d = 6 mm, length = 20 mm }
  pin_b = dowel_pin { label = "Pin B", d = 8 mm, length = 25 mm }
  pin_c = dowel_pin { label = "Pin C", d = 10 mm, length = 30 mm }
  join pin_a on shell.block_body.top
  join pin_b on shell.block_body.top { at = 15 mm }
  join pin_c on shell.block_body.top { at = 30 mm }
}
"#;
    let design = build(main, &[("std/dowel.arcl", std_pin)]);
    let doc = paper(&empty_inputs(&design));
    let pin_sections: Vec<&str> = doc
        .pieces
        .iter()
        .filter_map(|piece| match piece {
            Piece::Section(_, title) if title.contains("Pin") || title.contains("Dowel") => {
                Some(title.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        pin_sections.len(),
        1,
        "expected one collapsed section, got {pin_sections:?}"
    );
    let summary = doc
        .pieces
        .iter()
        .find_map(|piece| match piece {
            Piece::Table(table) if table.heads.len() == 2 && table.rows.len() == 3 => Some(table),
            _ => None,
        })
        .expect("expected 3-row collapsed summary table");
    let first_col: Vec<String> = summary
        .rows
        .iter()
        .map(|row| {
            row[0]
                .iter()
                .filter_map(|run| match run {
                    Run::Text(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect::<String>()
        })
        .collect();
    assert_eq!(first_col, vec!["Pin A", "Pin B", "Pin C"]);
}

#[test]
fn structural_role_names_disambiguate_duplicate_modules() {
    let src = r#"arc 0.1.0

part unit_mod {
  about = "reduction unit"
  in speed: rate
  in kind: text
  in limit: stress
  stress = 10 MPa
  check stress <= limit, "unit holds"
}

part named_mod {
  about = "reduction unit"
  in title_text: text
  in speed: rate
  in limit: stress
  name = title_text
  stress = 10 MPa
  check stress <= limit, "unit holds"
}

part branch {
  about = "sub branch"
  in limit: stress
  item = unit_mod { speed = 300 rpm, kind = "straight", limit = limit }
}

part rig {
  primary_stage = unit_mod { speed = 980 rpm, kind = "straight", limit = 100 MPa }
  secondary_stage = unit_mod { speed = 200 rpm, kind = "straight", limit = 100 MPa }
  named_a = named_mod { speed = 500 rpm, limit = 100 MPa, title_text = "Input stage" }
  named_b = named_mod { speed = 400 rpm, limit = 100 MPa, title_text = "Output stage" }
  m1 = unit_mod { speed = 700 rpm, kind = "spur", limit = 100 MPa }
  m2 = unit_mod { speed = 350 rpm, kind = "helical", limit = 100 MPa }
  left = branch { limit = 100 MPa }
  right = branch { limit = 100 MPa }
}
"#;
    let design = build(src, &[]);
    let speech = Speech::of(&design.root);
    let graph = Graph::new(&design);
    let rows = judge::rows(&design, &graph, speech);
    let heads = Heads::of(&design.root, &graph, &rows);
    let all_titles = titles(&design.root, &heads, speech);

    for title in all_titles.values() {
        assert!(!title.contains('_'), "underscore in title: {title}");
    }

    let primary = design.root.find("primary_stage").unwrap();
    let secondary = design.root.find("secondary_stage").unwrap();
    assert_eq!(qualified(primary, &[secondary], speech), "primary stage");
    assert_eq!(qualified(secondary, &[primary], speech), "secondary stage");

    let named_a = design.root.find("named_a").unwrap();
    let named_b = design.root.find("named_b").unwrap();
    assert_eq!(qualified(named_a, &[named_b], speech), "Input stage");
    assert_eq!(qualified(named_b, &[named_a], speech), "Output stage");

    let m1 = design.root.find("m1").unwrap();
    let m2 = design.root.find("m2").unwrap();
    let q_m1 = qualified(m1, &[m2], speech);
    assert!(
        q_m1.contains("spur") && !q_m1.contains("rpm"),
        "expected text fact before numeric speed, got {q_m1}"
    );

    let left_item = design.root.find("left.item").unwrap();
    let right_item = design.root.find("right.item").unwrap();
    assert_eq!(qualified(left_item, &[right_item], speech), "left / item");
    assert_eq!(qualified(right_item, &[left_item], speech), "right / item");
}

#[test]
fn vietnamese_overrides_translate_leaked_terms_without_breaking_scoped_keys() {
    let vi = Speech { foreign: true };
    assert_eq!(vi.say("pitch"), "bước");
    assert_eq!(vi.say("total"), "tổng");
    assert_eq!(vi.say("gear_force.total"), "lực tổng");
    assert_eq!(vi.say("chain_drive.pitch"), "bước xích");
    assert_eq!(vi.name_or("rolling bearings"), "ổ lăn");
    assert_eq!(vi.name("rolling_bearings"), "ổ lăn");
    assert_eq!(vi.name("open_low"), "hiệu suất dưới (để hở)");
    assert_eq!(vi.say("Belt life change"), "Thay đổi tuổi thọ đai");
    assert_eq!(vi.say("Belt centre"), "Khoảng cách trục đai");
    assert_eq!(vi.say("Box ratio"), "Tỷ số truyền hộp");
    assert_eq!(vi.say("Middle"), "Giữa");
    assert_eq!(vi.say("Sprocket teeth"), "Số răng đĩa xích");
    assert_eq!(vi.say("Duty"), "Chế độ làm việc");
    assert_eq!(vi.say("Out of scope"), "Ngoài phạm vi");
}

#[test]
fn cover_title_unwraps_author_arrays_without_empty_items() {
    use arc_design::Value;

    let list = Value::List(vec![
        Value::Text("Ghi chú: để trống".to_owned()),
        Value::Text(String::new()),
    ]);
    assert_eq!(super::front::flattened(&list), "Ghi chú: để trống");
    let empty = Value::List(vec![Value::Text(String::new()), Value::Text(String::new())]);
    assert_eq!(super::front::flattened(&empty), "");
    let pair = Value::List(vec![
        Value::Text("A".to_owned()),
        Value::Text("B".to_owned()),
    ]);
    assert_eq!(super::front::flattened(&pair), "A, B");

    let src = r#"arc 0.1.0

part rig {
  cad = {
    language = "vi",
    title = {
      drawn = ["Ghi chú: để trống", ""],
      checked = ["", ""]
    }
  }
}
"#;
    let design = build(src, &[]);
    let meta = super::ReportMeta::from_root(&design.root).unwrap();
    let built = super::front::title(
        &design.root,
        Speech { foreign: true },
        "Test".to_owned(),
        &meta,
    );
    assert_eq!(
        built.people,
        vec![("Người thiết kế".to_owned(), "Ghi chú: để trống".to_owned())]
    );
}

#[test]
fn conclusion_drops_self_identity_rows_and_keeps_real_checks() {
    let src = r#"arc 0.1.0

part rig {
  limit = 10 N
  actual = 10 N
  load = 90 N
  cap = 100 N
  least = 40 mm
  seat = 40 mm
  bad = 30 mm
  check 10 >= 10, "trivial ten"
  check 95 <= 95, "trivial ninety five"
  check actual >= limit, "boundary holds"
  check load <= cap, "load holds"
  check seat >= least, "length bound"
  check bad >= least, "length fail"
}
"#;
    let design = build(src, &[]);
    let speech = Speech { foreign: true };
    let graph = Graph::new(&design);
    let rows = judge::rows(&design, &graph, speech);
    for trivial in ["trivial ten", "trivial ninety five"] {
        let row = rows
            .iter()
            .find(|r| r.check.say.as_deref() == Some(trivial))
            .unwrap();
        assert!(row.main(), "expected {trivial} to be main");
        assert!(row.identity(), "expected {trivial} to be identity");
    }
    let heads = Heads::of(&design.root, &graph, &rows);
    let page = super::page::Page {
        design: &design,
        graph: &graph,
        speech,
        rows: &rows,
        titles: titles(&design.root, &heads, speech),
        heads: &heads,
    };
    let kept: Vec<&str> = super::front::close_rows(&page)
        .into_iter()
        .filter_map(|row| row.check.say.as_deref())
        .collect();
    assert!(!kept.contains(&"trivial ten"), "{kept:?}");
    assert!(!kept.contains(&"trivial ninety five"), "{kept:?}");
    assert!(!kept.contains(&"length bound"), "{kept:?}");
    assert!(kept.contains(&"boundary holds"), "{kept:?}");
    assert!(kept.contains(&"load holds"), "{kept:?}");
    assert!(kept.contains(&"length fail"), "{kept:?}");
}

#[test]
fn vietnamese_labels_cover_groove_travel_and_drive_terms() {
    let speech = Speech { foreign: true };
    for key in [
        "groove_size",
        "belt travel",
        "part time",
        "part ratio",
        "sprocket d",
        "power duty",
        "heat factor",
        "motor rated",
        "Heat power",
        "Total ratio",
        "Chain travel",
        "Chain pitch d",
        "Pull up",
        "Pull side",
        "Overlap part",
        "Topic",
        "Scope / Assumption",
        "Source document",
    ] {
        assert!(speech.known(key).is_some(), "missing vi entry for {key}");
    }
    let gap = speech.quoted("2 here and no `belt_travel`");
    assert_eq!(
        gap,
        "Có 2 vị trí nhưng chưa có khoảng dịch chỉnh trục của bộ truyền đai"
    );
}

#[test]
fn child_calculations_inherit_faster_stage_flow_past_topical_node() {
    let std_box = r#"arc 0.1.0

part case_calc {
  about = "case dimensions"
  dossier = { chapter = "Housing", rank = 1 }
  in width_in: length
  out_span = width_in + 10 mm
  check out_span > 0 mm, "case fits"
}
"#;
    let main = r#"arc 0.1.0

use std/case

part stage {
  about = "primary stage"
  in speed: rate
  in torque: torque
  load = torque / (10 mm)
  width = 40 mm
  check load > 0 N, "stage loaded"
}

part reaction_calc {
  about = "support reaction"
  in force: force
  in span: length
  moment = force * span / 4
  check moment > 0 Nm, "reaction computed"
}

part fatigue_calc {
  about = "fatigue life"
  in moment: torque
  stress = moment / (1000 mm^3)
  check stress <= 500 MPa, "fatigue holds"
}

part rated_check {
  about = "speed rated check"
  in speed: rate
  in moment: torque
  power = speed * moment / (1 rad)
  check power > 0 W, "rated holds"
}

part rig {
  fast = stage { speed = 465 rpm, torque = 100 Nm }
  slow = stage { speed = 37.2 rpm, torque = 500 Nm }
  box_dim = case_calc { width_in = slow.width }
  reaction = reaction_calc { force = fast.load, span = box_dim.out_span }
  rated = rated_check { speed = 465 rpm, moment = reaction.moment }
  fatigue = fatigue_calc { moment = reaction.moment }
  extra = reaction_calc { force = 20 N, span = 100 mm }
  extra_rated = rated_check { speed = 465 rpm, moment = extra.moment }
  out_power = 5 kW
  check out_power <= 10 kW, "rig holds"
}
"#;
    let design = build(main, &[("std/case.arcl", std_box)]);
    let speech = Speech::of(&design.root);
    let graph = Graph::new(&design);
    let rows = judge::rows(&design, &graph, speech);
    let heads = Heads::of(&design.root, &graph, &rows);
    let paths: Vec<&str> = heads.all.iter().map(|h| h.node.path.as_str()).collect();
    let at = |name: &str| paths.iter().position(|p| *p == name).unwrap();
    let slow_at = at("rig.slow");
    assert!(at("rig.fast") < at("rig.reaction"), "{paths:?}");
    assert!(at("rig.reaction") < slow_at, "{paths:?}");
    assert!(at("rig.rated") < slow_at, "{paths:?}");
    assert!(at("rig.fatigue") < slow_at, "{paths:?}");
    assert!(at("rig.extra") < slow_at, "{paths:?}");
    assert!(at("rig.extra_rated") < slow_at, "{paths:?}");
}

#[test]
fn multi_rate_planner_does_not_donate_top_speed_to_later_stage() {
    let main = r#"arc 0.1.0

part planner {
  about = "speed plan"
  in motor_speed: rate
  in mid_speed: rate
  stage_a = motor_speed / 3
  stage_b = mid_speed / 2
  check stage_a > stage_b, "speeds decrease"
}

part stage {
  about = "direct rated stage"
  in speed: rate
  in torque: torque
  stress = torque / (1000 mm^3)
  check stress <= 500 MPa, "stage holds"
}

part unrated_stage {
  about = "unrated downstream check"
  in turns: number
  ratio = turns / 1000
  check ratio <= 100000, "ratio holds"
}

part rig {
  plan = planner { motor_speed = 1460 rpm, mid_speed = 37.2 rpm }
  later = unrated_stage { turns = plan.stage_b * 1 h / (1 turn) }
  first = stage { speed = plan.stage_a, torque = 100 Nm }
}
"#;
    let design = build(main, &[]);
    let speech = Speech::of(&design.root);
    let graph = Graph::new(&design);
    let rows = judge::rows(&design, &graph, speech);
    let heads = Heads::of(&design.root, &graph, &rows);
    let paths: Vec<&str> = heads.all.iter().map(|h| h.node.path.as_str()).collect();
    let at = |name: &str| paths.iter().position(|p| *p == name).unwrap();
    assert!(at("rig.plan") < at("rig.first"), "{paths:?}");
    assert!(at("rig.first") < at("rig.later"), "{paths:?}");
}

#[test]
fn drawing_labels_hide_raw_filenames_and_clean_cycle_paths() {
    let numbered_src = r#"arc 0.1.0

part cap {
  name = "Cover"
}

part mid {
  shut_back = cap {}
}

part rig {
  cad = { title = { number = "WG-00" } }
  mid = mid {}
}
"#;
    let design = build(numbered_src, &[]);
    let root_num = design
        .root
        .hint("cad", "title")
        .and_then(|t| t.field("number"))
        .and_then(arc_design::Value::text);
    let part = design.root.find("mid.shut_back");
    let speech = Speech { foreign: true };
    assert_eq!(
        super::front::sheet_label(Some(&design.root), root_num, 0, "reducer", speech),
        "WG-00"
    );
    assert_eq!(
        super::front::sheet_label(part, root_num, 1, "mid.shut_back.cap", speech),
        "WG-01"
    );
    assert_eq!(
        super::front::sheet_label(part, None, 1, "mid.shut_back.pinion", speech),
        "Mid / shut back / bánh răng nhỏ"
    );
    let raw_label = super::front::sheet_label(part, None, 1, "mid.shut_back.cap", speech);
    assert!(!raw_label.contains('_') && !raw_label.contains(".dxf"));

    let graph = Graph::new(&design);
    let rows = judge::rows(&design, &graph, speech);
    let heads = Heads::of(&design.root, &graph, &rows);
    let page = super::page::Page {
        design: &design,
        graph: &graph,
        speech,
        rows: &rows,
        titles: titles(&design.root, &heads, speech),
        heads: &heads,
    };
    let cleaned = super::clean_path(&page, "rig.mid.shut_back.outer_diam");
    assert!(
        !cleaned.contains('_') && !cleaned.contains('.'),
        "{cleaned}"
    );
    assert_eq!(cleaned, "rig / mid / shut back / outer diam");
}

fn rig_table(design: &arc_design::Design) -> Vec<(String, String, String)> {
    let speech = Speech::of(&design.root);
    let graph = Graph::new(design);
    let rows = judge::rows(design, &graph, speech);
    let heads = Heads::of(&design.root, &graph, &rows);
    let page = super::page::Page {
        design,
        graph: &graph,
        speech,
        rows: &rows,
        titles: titles(&design.root, &heads, speech),
        heads: &heads,
    };
    let text = |cell: &[Run]| {
        cell.iter()
            .map(|run| match run {
                Run::Text(text) => text.as_str(),
                _ => "",
            })
            .collect::<String>()
    };
    page.toleranced()
        .iter()
        .map(|row| (text(&row[0]), text(&row[1]), text(&row[2])))
        .collect()
}

#[test]
fn a_size_handed_down_to_its_shape_counts_once() {
    let src = r#"arc 0.1.0

part ring {
  in bore = 30 mm
  body = tube { d = 60 mm, bore = bore, length = 10 mm }
}

part wheel {
  name = "Wheel"
  crown = ring { bore = fit(50 mm, "H7") }
}

part axle {
  name = "Axle"
  left = cylinder { d = 20 mm k6, length = 10 mm }
  right = cylinder { d = 20 mm k6, length = 10 mm }
  join right on left.end
}

part rig {
  wheel = wheel {}
  axle = axle {}
  join axle on wheel
}
"#;
    let found = rig_table(&build(src, &[]));
    let count = |part: &str| {
        let rows: Vec<_> = found.iter().filter(|row| row.0 == part).collect();
        assert_eq!(rows.len(), 1, "{found:?}");
        rows[0].2.clone()
    };
    assert_eq!(count("Wheel"), "1");
    assert_eq!(count("Axle"), "2");
}

#[test]
fn a_largest_value_names_each_sign_once() {
    let src = r#"arc 0.1.0

part seat {
  in outside = 90 mm
}

part rig {
  about = "the widest seat"
  one = seat {}
  two = seat {}
  three = seat { outside = 120 mm }
  widest = max(one.outside, two.outside, three.outside)
  even = max(one.outside, two.outside)
  check widest <= 200 mm, "the seat is too wide"
  check even <= 200 mm, "the seats are too wide"
}
"#;
    let design = build(src, &[]);
    let graph = Graph::new(&design);
    let reach = super::reach::Reach::new(&graph, &[], &design.root, Vec::new(), &[]);
    let mut signs = super::sign::Signs::default();
    for node in &design.root.nodes {
        let fact = node
            .facts
            .iter()
            .find(|fact| fact.name == "outside")
            .unwrap();
        signs.add(
            (node.path.clone(), "outside".to_owned()),
            node,
            ("outside", &fact.value),
        );
    }
    let written = |words, text: &str| {
        super::math::Writer {
            reach: &reach,
            signs: &signs,
            speech: Speech::of(&design.root),
            scope: &design.root,
            words,
        }
        .text(text)
        .unwrap()
    };
    use super::math::Words;
    use super::piece::Math;
    for words in [Words::Names, Words::Values] {
        let three = written(words, "max(one.outside, two.outside, three.outside)");
        assert!(
            matches!(&three, Math::Call(_, all) if all.len() == 2),
            "{three:?}"
        );
        let two = written(words, "max(one.outside, two.outside)");
        assert_eq!(two, written(words, "one.outside"));
    }
}
