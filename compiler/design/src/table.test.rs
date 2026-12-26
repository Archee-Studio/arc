use super::{bundled_table, candidates, parse_table};
use crate::library::Library;
use crate::model::{design, survey};
use crate::value::Value;

#[test]
fn parses_units_metadata_decimal_commas_and_blank_lines() {
    let tsv = "\
# source: Catalog A, table 1
# extra note ignored

torque[Nm]\td_min[mm]\tangle[deg]\tspeed[rpm]\tforce[kN]\tz\tlabel\tactive
6,3\t10\t15,5\t1500\t1.25\t3\tstandard\ttrue

31.5\t18,0\t30\t750\t2,5\t6\theavy\tfalse
";
    let table = parse_table("test.tsv", tsv).expect("parse valid tsv");
    assert_eq!(table.source.as_deref(), Some("Catalog A, table 1"));
    assert_eq!(table.rows.len(), 2);

    let first = &table.rows[0];
    let torque = first
        .field("torque")
        .and_then(Value::number)
        .expect("torque");
    assert_eq!(torque.unit.as_deref(), Some("Nm"));
    assert!((torque.base - 6.3e6).abs() < 1e-6);

    let d_min = first.field("d_min").and_then(Value::number).expect("d_min");
    assert_eq!(d_min.unit.as_deref(), Some("mm"));
    assert!((d_min.base - 10.0).abs() < 1e-9);

    let angle = first.field("angle").and_then(Value::number).expect("angle");
    assert_eq!(angle.unit.as_deref(), Some("deg"));
    assert!((angle.base - 15.5_f64.to_radians()).abs() < 1e-9);

    let speed = first.field("speed").and_then(Value::number).expect("speed");
    assert_eq!(speed.unit.as_deref(), Some("rpm"));
    assert!((speed.base - 1500.0 * std::f64::consts::TAU / 60.0).abs() < 1e-6);

    let force = first.field("force").and_then(Value::number).expect("force");
    assert_eq!(force.unit.as_deref(), Some("kN"));
    assert!((force.base - 1.25e6).abs() < 1e-6);

    let z = first.field("z").and_then(Value::number).expect("z");
    assert_eq!(z.dims, [0; 5]);
    assert!((z.base - 3.0).abs() < 1e-9);

    assert_eq!(first.field("label").and_then(Value::text), Some("standard"));
    assert_eq!(first.field("active").and_then(Value::flag), Some(true));

    let second = &table.rows[1];
    let f2 = second.field("force").and_then(Value::number).expect("f2");
    assert!((f2.base - 2.5e6).abs() < 1e-6);
    assert_eq!(second.field("active").and_then(Value::flag), Some(false));
}

#[test]
fn rejects_bad_column_count_with_file_and_line() {
    let tsv = "# comment\ntorque[Nm]\td[mm]\n10\t20\n30\n";
    let err = parse_table("bad.tsv", tsv).expect_err("must fail");
    assert!(
        err.contains("bad.tsv:4") && err.contains("expected 2 columns, got 1"),
        "{err}"
    );
}

#[test]
fn rejects_unknown_unit_and_malformed_headers() {
    let err = parse_table("unit.tsv", "torque[bogus]\n10\n").expect_err("unknown unit must fail");
    assert!(err.contains("unit.tsv:1") && err.contains("bogus"), "{err}");

    let err = parse_table("open.tsv", "torque[Nm\n10\n").expect_err("unclosed bracket must fail");
    assert!(err.contains("open.tsv:1"), "{err}");

    let err =
        parse_table("dup.tsv", "d[mm]\td[cm]\n1\t2\n").expect_err("duplicate column must fail");
    assert!(err.contains("duplicate column `d`"), "{err}");

    let err =
        parse_table("empty.tsv", "# only comment\n\n").expect_err("headerless table must fail");
    assert!(err.contains("empty.tsv"), "{err}");
}

#[test]
fn rejects_non_numeric_cell_in_unit_column_and_path_traversal() {
    let err = parse_table("cell.tsv", "torque[Nm]\nnot_a_number\n")
        .expect_err("non-numeric cell must fail");
    assert!(err.contains("cell.tsv:2"), "{err}");

    assert!(candidates("main.arcl", "../secret.tsv").is_err());
    assert!(candidates("main.arcl", "/etc/passwd").is_err());
}

#[test]
fn a_column_with_one_word_in_it_is_all_words() {
    let table = parse_table("sizes.tsv", "name\tcount\n6204\t1\n7208 AC\t2\n").unwrap();
    let first = &table.rows[0];
    assert_eq!(first.field("name").and_then(Value::text), Some("6204"));
    assert!(first.field("count").and_then(Value::number).is_some());
}

#[test]
fn every_bundled_table_reads_and_names_its_source() {
    for name in ["bearing.tsv", "steel.tsv"] {
        let raw = bundled_table(name).unwrap();
        let parsed = parse_table(name, raw).unwrap();
        assert!(parsed.rows.len() > 5, "{name}");
        assert!(parsed.source.is_some(), "{name}");
    }
}

#[test]
fn a_bundled_table_composes_with_pick() {
    let arcl = "\
arc 0.1.0
part main {
  let rows = table(\"bearing.tsv\")
  let row = pick(rows, \"name\", \"6208\")
  src = table_source(\"bearing.tsv\")
  rated = row.dynamic
}
";
    let lib = Library::load("demo.arcl", &|name| {
        (name == "demo.arcl").then(|| arcl.to_owned())
    })
    .unwrap();
    assert!(survey(&lib).reports.is_empty());
    let (built, _) = design(&lib, Some("main")).unwrap();
    let fact = |name: &str| built.root.facts.iter().find(|f| f.name == name).unwrap();
    assert_eq!(fact("rated").value.to_string(), "32.5 kN");
    assert!(
        fact("src")
            .value
            .text()
            .is_some_and(|text| text.contains("NTN"))
    );
}

#[test]
fn resolves_project_relative_tables_folder() {
    let custom_tsv = "# source: Shop catalog\ntorque[Nm]\tod[mm]\n50\t80\n100\t110\n";
    let arcl = "\
arc 0.1.0
part custom {
  in req: torque
  let rows = table(\"shop.tsv\")
  let row = pick(rows, \"torque\", req)
  src = table_source(\"shop.tsv\")
  od = row.od
}
part main {
  c = custom { req = 75 Nm }
}
";
    let lib = Library::load("proj/main.arcl", &|name| match name {
        "proj/main.arcl" => Some(arcl.to_owned()),
        "proj/tables/shop.tsv" => Some(custom_tsv.to_owned()),
        _ => None,
    })
    .expect("load proj");
    let (built, _) = design(&lib, Some("main")).expect("design main");
    let child = built
        .root
        .nodes
        .iter()
        .find(|n| n.name == "c")
        .expect("child c");
    let od = child.facts.iter().find(|f| f.name == "od").expect("od");
    assert_eq!(od.value.to_string(), "110 mm");
    let src = child.facts.iter().find(|f| f.name == "src").expect("src");
    assert_eq!(src.value.text(), Some("Shop catalog"));
}

#[test]
fn table_converts_affine_temperature_units_to_kelvin() {
    let tsv = "idx\ttemp[degC]\tfahr[degF]\n1\t25\t68\n";
    let arcl = "\
arc 0.1.0
part main {
  let rows = table(\"temps.tsv\")
  let row = pick(rows, \"idx\", 1)
  t_c = row.temp
  t_f = row.fahr
}
";
    let lib = Library::load("proj/main.arcl", &|name| match name {
        "proj/main.arcl" => Some(arcl.to_owned()),
        "proj/tables/temps.tsv" => Some(tsv.to_owned()),
        _ => None,
    })
    .expect("load temps");
    let (built, _) = design(&lib, Some("main")).expect("design temps");
    let t_c = built.root.facts.iter().find(|f| f.name == "t_c").unwrap();
    let t_f = built.root.facts.iter().find(|f| f.name == "t_f").unwrap();
    assert!((t_c.value.number().unwrap().base - 298.15).abs() < 1e-6);
    assert!((t_f.value.number().unwrap().base - 293.15).abs() < 1e-6);
}
