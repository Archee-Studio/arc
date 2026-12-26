use std::fs;
use std::process::Command;

use serde_json::Value;

fn run_arc(args: &[&str]) -> (i32, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (
        done.status.code().unwrap_or(2),
        String::from_utf8(text).unwrap(),
    )
}

#[test]
fn must_match_and_strict_rules_fail_closed_with_fixit() {
    let dir = crate::place::own(module_path!()).join("p4_rules");
    fs::create_dir_all(&dir).unwrap();
    let design = dir.join("box.arcl");
    let rule = dir.join("must.arql");
    let opt_rule = dir.join("opt.arql");
    fs::write(
        &design,
        "arc 0.1.0\npart box_part {\n  shaft = cylinder { d = 20 mm, length = 40 mm }\n  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n  join shaft on body.top\n}\n",
    )
    .unwrap();
    fs::write(
        &rule,
        "arc 0.1.0\nrule need_tube {\n  for t in tube\n  check t.d > 10 mm\n  say \"must match: every tube needs od > 10 mm\"\n}\n",
    )
    .unwrap();
    fs::write(
        &opt_rule,
        "arc 0.1.0\nrule optional_tube {\n  for t in tube\n  check t.d > 10 mm\n  say \"tube check\"\n}\n",
    )
    .unwrap();

    let (code, out) = run_arc(&["verify", design.to_str().unwrap(), rule.to_str().unwrap()]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("must match"), "{out}");
    assert!(out.contains("cylinder"), "{out}");

    let (code, out) = run_arc(&[
        "verify",
        design.to_str().unwrap(),
        opt_rule.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{out}");

    let (code, out) = run_arc(&[
        "verify",
        design.to_str().unwrap(),
        opt_rule.to_str().unwrap(),
        "--strict-rules",
    ]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("must match"), "{out}");
}

#[test]
fn headroom_ranks_checks_and_agrees_in_text_and_json() {
    let dir = crate::place::own(module_path!()).join("p14_p17_headroom");
    fs::create_dir_all(&dir).unwrap();
    let design = dir.join("margins.arcl");
    let rule = dir.join("agree.arql");
    fs::write(
        &design,
        "arc 0.1.0\npart shaft_check {\n  in sf = 1.527\n  in wide = 180 mm\n  in mid = 80 mm\n  t_a = 101.5 Nm\n  t_b = 100 Nm\n  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n  check wide >= 100 mm\n  check mid <= 100 mm\n  check sf >= 1.5\n}\n",
    )
    .unwrap();
    fs::write(
        &rule,
        "arc 0.1.0\nrule torque_agrees {\n  for p in part\n  where p.name == \"shaft_check\"\n  check agrees(p.t_a, p.t_b, 2)\n  say \"independent torque models agree\"\n}\n",
    )
    .unwrap();

    let (code, out) = run_arc(&[
        "verify",
        design.to_str().unwrap(),
        rule.to_str().unwrap(),
        "--headroom",
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("headroom (tightest checks):"), "{out}");
    assert!(out.contains("1.50% diff (tol 2.00%)"), "{out}");
    assert!(out.contains("+1.8%"), "{out}");

    let (code, json_out) = run_arc(&[
        "verify",
        design.to_str().unwrap(),
        rule.to_str().unwrap(),
        "--headroom",
        "--json",
    ]);
    assert_eq!(code, 0, "{json_out}");
    let parsed: Value = serde_json::from_str(&json_out).unwrap();
    let rows = parsed["headroom"].as_array().unwrap();
    assert!(rows.len() >= 4, "{parsed}");
    assert_eq!(rows[0]["source"], "agrees");
    assert_eq!(rows[0]["rank"], 1);
    assert!((rows[0]["rel_diff_pct"].as_f64().unwrap() - 1.5).abs() < 1e-6);
    assert_eq!(rows[1]["rank"], 2);
    assert!((rows[1]["margin_pct"].as_f64().unwrap() - 1.8).abs() < 0.05);

    let (code, fast_json) = run_arc(&[
        "verify",
        design.to_str().unwrap(),
        "--fast",
        "--headroom",
        "--json",
    ]);
    assert_eq!(code, 0, "{fast_json}");
    let fast_parsed: Value = serde_json::from_str(&fast_json).unwrap();
    assert!(fast_parsed["headroom"].is_array());
}

#[test]
fn dead_check_lint_reports_tautology_unused_param_and_zero_count() {
    let dir = crate::place::own(module_path!()).join("p5_lint");
    fs::create_dir_all(&dir).unwrap();
    let design = dir.join("lint.arcl");
    fs::write(
        &design,
        "arc 0.1.0\npart rib {\n  in t = 5 mm\n  body = block { length = 20 mm, width = t, height = 10 mm }\n  check t >= 3 mm\n}\npart main {\n  in unused_k = 7 mm\n  in span = 40 mm\n  base = block { length = span, width = 30 mm, height = 10 mm }\n  r = rib {}\n  join r on base.top { count = 0 }\n  check 5 mm > 0 mm\n  check span >= 20 mm\n}\n",
    )
    .unwrap();

    let (code, out) = run_arc(&["verify", design.to_str().unwrap()]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("tautological check `5 mm > 0 mm`"), "{out}");
    assert!(out.contains("unused parameter `in unused_k`"), "{out}");
    assert!(out.contains("count = 0"), "{out}");
}
