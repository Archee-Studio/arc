use std::fs;
use std::process::Command;

use serde_json::Value;

const PARTS: &str = "arc 0.1.0

part post {
  material = \"C45\"
  density = 8000 kg/m^3
  body = cylinder { d = 20 mm, length = 100 mm }
}

part plate {
  material = \"C45\"
  density = 8000 kg/m^3
  body = block { length = 100 mm, width = 50 mm, height = 10 mm }
}

part stand {
  base = plate {}
  posts = post {}
  other = post {}
  join posts on base.body.top { centred = true }
  join other on posts.body.right { centred = true }
}
";

fn cost(name: &str, prices: &str) -> Value {
    let home = crate::place::own(module_path!());
    let (file, list) = (
        home.join(format!("cost_{name}.arcl")),
        home.join(format!("cost_{name}.json")),
    );
    fs::write(&file, PARTS).unwrap();
    fs::write(&list, prices).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("read")
        .arg(&file)
        .arg("--json")
        .arg("--cost")
        .arg(&list)
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
    serde_json::from_slice(&done.stdout).unwrap()
}

#[test]
fn a_price_is_stock_and_time_and_a_quote_goes_before_it() {
    let rates = r#""making": { "hour": 60, "setup_min": 10, "cm3_per_min": { "c45": 5 } }"#;
    let whole = cost(
        "whole",
        &format!(
            r#"{{ "budget": 30, "per_kg": {{ "C45": 2 }}, {rates}, "each": {{ "base": 20 }} }}"#
        ),
    );
    let posts = 2.0 * (2.0 * std::f64::consts::PI * 10.0 * 10.0 * 100.0 * 8e-6 + 5.0);
    let known = whole["known"].as_f64().unwrap();
    assert!((known - posts - 20.0).abs() < 0.1, "{known} {posts}");
    assert_eq!(whole["verdict"], "over", "{whole}");

    let open = cost("open", r#"{ "budget": 34, "each": { "base": 20 } }"#);
    assert_eq!(open["open"], 1, "{open}");
    assert_eq!(open["verdict"], "unsure", "{open}");
}

#[test]
fn the_printed_lines_add_up_to_the_total_to_the_cent() {
    let rest =
        r#""fitting": { "hour": 22.22, "hours": 1.3 }, "transport": 7.77, "tax_percent": 8.25"#;
    let all = cost(
        "sum",
        &format!(
            r#"{{ "count": 3, "each": {{ "base": 3.333, "posts": 1.116, "other": 1.116 }}, {rest} }}"#
        ),
    );
    let cents = |value: &Value| (value.as_f64().unwrap() * 100.0).round();
    let lines = all["lines"].as_array().unwrap().iter();
    let lines: f64 = lines.map(|line| cents(&line["amount"])).sum();
    assert_eq!(lines, cents(&all["parts"]), "{all}");
    let more = cents(&all["fitting"]["amount"]) + cents(&all["transport"]);
    let sum = lines + more + cents(&all["tax"]["amount"]);
    assert_eq!(sum, cents(&all["known"]), "{all}");
}
