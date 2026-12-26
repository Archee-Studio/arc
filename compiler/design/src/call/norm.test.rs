use crate::library::Library;
use crate::{Value, design};

fn run(src: &str) -> Result<crate::Design, String> {
    let lib = Library::load("t.arcl", &|p| (p == "t.arcl").then(|| src.to_owned()))
        .map_err(|e| format!("{e:?}"))?;
    design(&lib, None)
        .map(|(d, _)| d)
        .map_err(|e| format!("{e:?}"))
}

fn num(d: &crate::Design, field: &str) -> f64 {
    d.root
        .fact(field)
        .and_then(Value::number)
        .map(|q| q.base)
        .unwrap_or(f64::NAN)
}

#[test]
fn non_contiguous_missing_and_ten_plus_rows_reduce_accurately() {
    let src = r#"arc 0.1.0
use std/drive
part p {
  non_contig = load_cycle { power = 3, steps = [
    { n = 1, load = 100 Nm, time = 10 s },
    { n = 5, load = 50 Nm, time = 10 s },
    { n = 99, load = 20 Nm, time = 10 s },
  ] }
  no_n = load_cycle { power = 3, steps = [
    { load = 100 Nm, time = 10 s },
    { load = 50 Nm, time = 10 s },
    { load = 20 Nm, time = 10 s },
  ] }
  twelve = load_cycle { power = 3, steps = [
    { load = 100 N, time = 1 s }, { load = 90 N, time = 1 s },
    { load = 80 N, time = 1 s }, { load = 70 N, time = 1 s },
    { load = 60 N, time = 1 s }, { load = 50 N, time = 1 s },
    { load = 40 N, time = 1 s }, { load = 30 N, time = 1 s },
    { load = 20 N, time = 1 s }, { load = 10 N, time = 1 s },
    { load = 0 N, time = 1 s }, { load = 100 N, time = 1 s },
  ] }
  check abs(non_contig.load - no_n.load) < 1e-6 Nm
  check non_contig.time == 30 s
  check twelve.time == 12 s
  check twelve.highest == 100 N
  check twelve.load > 60 N and twelve.load < 80 N
  a = non_contig.load
  b = twelve.load
  t = twelve.time
}
"#;
    let d = run(src).unwrap_or_else(|e| panic!("unexpected error: {e}"));
    let expected_nc = ((100.0_f64.powi(3) + 50.0_f64.powi(3) + 20.0_f64.powi(3)) / 3.0).cbrt();
    let got_nc = num(&d, "a") / 1e6;
    assert!(
        (got_nc - expected_nc).abs() < 1e-4,
        "{got_nc} vs {expected_nc}"
    );
    let vals = [
        100.0, 90.0, 80.0, 70.0, 60.0, 50.0, 40.0, 30.0, 20.0, 10.0, 0.0, 100.0,
    ];
    let expected_12 = (vals.iter().map(|v| v * v * v).sum::<f64>() / 12.0).cbrt();
    let got_12 = num(&d, "b") / 1000.0;
    assert!(
        (got_12 - expected_12).abs() < 1e-4,
        "{got_12} vs {expected_12}"
    );
    assert!((num(&d, "t") - 12.0).abs() < 1e-6);
}

fn check_messages(src: &str) -> String {
    let lib = Library::load("t.arcl", &|p| (p == "t.arcl").then(|| src.to_owned()))
        .unwrap_or_else(|e| panic!("load: {e:?}"));
    match design(&lib, None) {
        Err(reports) => format!("{reports:?}"),
        Ok((d, reports)) => {
            let mut msgs: Vec<String> = reports.iter().map(|r| format!("{r:?}")).collect();
            for check in &d.checks {
                if !check.pass {
                    msgs.push(format!("{:?}", check.say));
                }
            }
            msgs.join("\n")
        }
    }
}

#[test]
fn empty_rows_and_partial_speed_report_clear_checks() {
    let err_empty =
        check_messages("arc 0.1.0\nuse std/drive\npart p {\n  c = load_cycle { steps = [] }\n}\n");
    assert!(
        err_empty.contains("give at least one step in steps"),
        "{err_empty}"
    );
    assert!(!err_empty.contains("no row has `n`"), "{err_empty}");

    let err_speed = check_messages(
        "arc 0.1.0\nuse std/drive\npart p {\n  c = load_cycle { steps = [{ load = 10 N, time = 2 s, speed = 50 rpm }, { load = 5 N, time = 2 s }] }\n}\n",
    );
    assert!(
        err_speed.contains("give every step with a load its speed, without a sign"),
        "{err_speed}"
    );
}
