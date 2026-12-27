use clap::Parser as _;
use std::fmt::Write as _;

use super::{
    Cli, act, cap_summary_lines, non_library_source_err, resolve_design_path, summarize_skill,
    trim_vec, with_top_recipes,
};

#[test]
fn non_library_source_error_suggests_read_tool_or_omitting_source() {
    let msg = non_library_source_err("design/parts/unit.arcl");
    assert!(
        msg.contains("--source is for a library file such as std/worm.arcl; `design/parts/unit.arcl` is not one"),
        "{msg}"
    );
    assert!(
        msg.contains("    fix: use the read tool to inspect workspace files, or omit --source to read solved values"),
        "{msg}"
    );
}

#[test]
fn summarize_skill_caps_output_at_forty_lines_and_includes_top_recipes() {
    let mut big = String::from("# Sheet\nSections: `arc --skill sheet KEY`\n");
    for i in 0..80 {
        let _line = writeln!(big, "- item {i}: hint detail");
    }
    let summary = summarize_skill(&["sheet".to_owned()], &big);
    assert!(
        summary.lines().count() <= 40,
        "got {} lines",
        summary.lines().count()
    );
    assert!(summary.contains("arc --skill sheet --summary"), "{summary}");
    assert!(summary.contains("use ./frame"), "{summary}");
    assert!(summary.contains("sheets ="), "{summary}");
    assert!(summary.contains("dims ="), "{summary}");
    assert!(summary.contains("sheet = \"A0\""), "{summary}");
    assert!(summary.contains("arc verify FILE --params"), "{summary}");
    assert!(
        summary.contains("arc pick FILE --at X,Y --json"),
        "{summary}"
    );
    assert!(summary.contains("full: `arc --skill sheet`"), "{summary}");
}

#[test]
fn with_top_recipes_stays_within_llm_budget_and_answers_top_five() {
    let raw = crate::help::card::llm();
    let out = with_top_recipes(raw);
    assert!(
        out.len() > 4 * 1024 && out.len() < 8000,
        "len={}",
        out.len()
    );
    for needle in [
        "use ./frame",
        "sheets =",
        "dims =",
        "sheet = \"A0\"",
        "arc verify FILE --params",
    ] {
        assert!(out.contains(needle), "missing `{needle}` in llm card");
    }
}

#[test]
fn trim_vec_and_cap_summary_lines_harden_output() {
    let cleaned = trim_vec(vec![" path ".to_owned(), String::new(), "value".to_owned()]);
    assert_eq!(cleaned, vec!["path", "value"]);

    let mut lines = String::new();
    for i in 0..50 {
        let _w = writeln!(lines, "row.{i}=10 mm");
    }
    let capped = cap_summary_lines(lines);
    assert_eq!(capped.lines().count(), 30);
    assert!(capped.contains("21 more lines"), "{capped}");
}

#[test]
fn resolve_design_path_leaves_prefixed_and_std_paths_alone() {
    assert_eq!(resolve_design_path("std/gear.arcl"), "std/gear.arcl");
    assert_eq!(resolve_design_path("design/gear.arcl"), "design/gear.arcl");
    assert_eq!(resolve_design_path("./gear.arcl"), "./gear.arcl");
    assert_eq!(resolve_design_path("README.md"), "README.md");
}

#[test]
fn verify_summary_and_inline_params_and_read_filters_work_end_to_end() {
    let dir = std::env::temp_dir().join(format!("arc_dispatch_dx_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("plate.arcl");
    std::fs::write(
        &file,
        "arc 0.1.0\n\npart plate {\n  in span = 40 mm\n  in depth = 20 mm\n  material = \"S235\"\n  area_est = span * depth\n  body = block { length = span, width = depth, height = 10 mm }\n  check span >= 50 mm, \"min span\"\n}\n",
    )
    .unwrap();
    let path = file.to_string_lossy().into_owned();

    let cli_fail = Cli::try_parse_from(["arc", "verify", &path, "--summary"]).unwrap();
    let (sum_fail, ok_fail) = act(cli_fail).ok().unwrap();
    assert!(!ok_fail, "{sum_fail}");
    assert!(sum_fail.contains("FAIL"), "{sum_fail}");
    assert!(sum_fail.contains("bbox "), "{sum_fail}");

    let cli_pass =
        Cli::try_parse_from(["arc", "verify", &path, "--params", "span=60mm,depth=30 mm"]).unwrap();
    let (verify_pass, ok_pass) = act(cli_pass).ok().unwrap();
    assert!(ok_pass, "{verify_pass}");
    assert!(verify_pass.contains("pass:"), "{verify_pass}");

    let cli_read_sum = Cli::try_parse_from([
        "arc",
        "read",
        &path,
        "--fields",
        "path, value",
        "--match",
        "area_est|depth",
        "--summary",
    ])
    .unwrap();
    let (read_out, read_ok) = act(cli_read_sum).ok().unwrap();
    assert!(read_ok, "{read_out}");
    assert!(read_out.contains("path=plate.area_est"), "{read_out}");
    assert!(read_out.contains("path=plate.depth"), "{read_out}");

    let cli_read_params = Cli::try_parse_from([
        "arc",
        "read",
        &path,
        "plate.area_est",
        "--params",
        "span=50mm,depth=10mm",
        "--json",
    ])
    .unwrap();
    let (read_json, rp_ok) = act(cli_read_params).ok().unwrap();
    assert!(rp_ok, "{read_json}");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&read_json).unwrap();
    assert_eq!(rows[0]["value"], 500.0);

    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn std_module_sig_and_summary_return_compact_api() {
    let sig_cli = Cli::try_parse_from(["arc", "read", "std/wormgear", "--sig"]).unwrap();
    let (sig_out, sig_ok) = act(sig_cli).ok().unwrap();
    assert!(sig_ok, "{sig_out}");
    assert_eq!(sig_out.lines().count(), 5, "{sig_out}");
    assert!(sig_out.len() <= 1536, "len={}:\n{sig_out}", sig_out.len());

    let sum_cli = Cli::try_parse_from(["arc", "read", "std/wormgear", "--summary"]).unwrap();
    let (sum_out, sum_ok) = act(sum_cli).ok().unwrap();
    assert!(sum_ok, "{sum_out}");
    assert_eq!(sig_out, sum_out);
}

#[test]
fn verify_summary_honors_strict_and_fast_and_non_summary_flags() {
    let dir = std::env::temp_dir().join(format!("arc_dispatch_flags_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bare = dir.join("bare.arcl");
    std::fs::write(
        &bare,
        "arc 0.1.0\n\npart bare {\n  in span = 40 mm\n  material = \"S235\"\n  body = block { length = span, width = 20 mm, height = 10 mm }\n}\n",
    )
    .unwrap();
    let bare_path = bare.to_string_lossy().into_owned();

    let strict_cli =
        Cli::try_parse_from(["arc", "verify", &bare_path, "--strict", "--summary"]).unwrap();
    let (strict_out, strict_ok) = act(strict_cli).ok().unwrap();
    assert!(
        !strict_ok,
        "expected --strict --summary to fail:\n{strict_out}"
    );
    assert!(strict_out.contains("FAIL"), "{strict_out}");
    assert!(strict_out.contains("ARC1001"), "{strict_out}");

    let strict_json_cli = Cli::try_parse_from([
        "arc",
        "verify",
        &bare_path,
        "--strict",
        "--summary",
        "--json",
    ])
    .unwrap();
    let (strict_json, strict_json_ok) = act(strict_json_cli).ok().unwrap();
    assert!(!strict_json_ok, "{strict_json}");
    let val: serde_json::Value = serde_json::from_str(&strict_json).unwrap();
    assert_eq!(val["pass"], serde_json::Value::Bool(false));

    let fast_cli =
        Cli::try_parse_from(["arc", "verify", &bare_path, "--fast", "--summary"]).unwrap();
    let (fast_out, fast_ok) = act(fast_cli).ok().unwrap();
    assert!(fast_ok, "{fast_out}");
    assert!(fast_out.contains("pass (fast):"), "{fast_out}");
    assert!(!fast_out.contains("bbox "), "{fast_out}");

    let out_dxf = dir.join("bare.dxf");
    let export_cli = Cli::try_parse_from([
        "arc",
        "verify",
        &bare_path,
        "--to",
        "dxf",
        "-o",
        &out_dxf.to_string_lossy(),
        "--summary",
    ])
    .unwrap();
    let (export_out, export_ok) = act(export_cli).ok().unwrap();
    assert!(export_ok, "{export_out}");
    assert!(
        out_dxf.is_file(),
        "expected --to dxf --summary to write {}",
        out_dxf.display()
    );

    let cert_path = dir.join("cert.json");
    let cert_cli = Cli::try_parse_from([
        "arc",
        "verify",
        &bare_path,
        "--cert",
        &cert_path.to_string_lossy(),
        "--summary",
    ])
    .unwrap();
    let (cert_out, cert_ok) = act(cert_cli).ok().unwrap();
    assert!(cert_ok, "{cert_out}");
    assert!(
        cert_path.is_file(),
        "expected --cert --summary to write {}",
        cert_path.display()
    );

    let checked = dir.join("checked.arcl");
    std::fs::write(
        &checked,
        "arc 0.1.0\n\npart checked {\n  in span = 40 mm\n  material = \"S235\"\n  body = block { length = span, width = 20 mm, height = 10 mm }\n  check span >= 50 mm, \"min span\"\n}\n",
    )
    .unwrap();
    let only_cli = Cli::try_parse_from([
        "arc",
        "verify",
        &checked.to_string_lossy(),
        "--only",
        "fail",
        "--summary",
    ])
    .unwrap();
    let (only_out, only_ok) = act(only_cli).ok().unwrap();
    assert!(!only_ok, "{only_out}");
    assert!(only_out.contains("min span"), "{only_out}");
    assert!(!only_out.contains("bbox "), "{only_out}");

    let diag_cli =
        Cli::try_parse_from(["arc", "verify", &bare_path, "--diagnostics", "--summary"]).unwrap();
    let (diag_out, diag_ok) = act(diag_cli).ok().unwrap();
    assert!(diag_ok, "{diag_out}");
    let diag: serde_json::Value = serde_json::from_str(&diag_out).unwrap();
    assert!(diag.get("diagnostics").is_some(), "{diag_out}");

    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn read_since_summary_and_filters_preserve_diff_behavior() {
    let dir = std::env::temp_dir().join(format!("arc_dispatch_since_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let old_file = dir.join("old.arcl");
    let new_file = dir.join("new.arcl");
    std::fs::write(
        &old_file,
        "arc 0.1.0\n\npart plate {\n  in span = 40 mm\n  material = \"S235\"\n  body = block { length = span, width = 20 mm, height = 10 mm }\n}\n",
    )
    .unwrap();
    std::fs::write(
        &new_file,
        "arc 0.1.0\n\npart plate {\n  in span = 60 mm\n  material = \"S235\"\n  body = block { length = span, width = 20 mm, height = 10 mm }\n}\n",
    )
    .unwrap();
    let old_path = old_file.to_string_lossy().into_owned();
    let new_path = new_file.to_string_lossy().into_owned();

    let base_cli = Cli::try_parse_from(["arc", "read", &new_path, "--since", &old_path]).unwrap();
    let (base_out, base_ok) = act(base_cli).ok().unwrap();
    assert!(base_ok, "{base_out}");

    let sum_cli =
        Cli::try_parse_from(["arc", "read", &new_path, "--since", &old_path, "--summary"]).unwrap();
    let (sum_out, sum_ok) = act(sum_cli).ok().unwrap();
    assert!(sum_ok, "{sum_out}");
    assert_eq!(sum_out, base_out);
    assert!(sum_out.contains("span"), "{sum_out}");
    assert!(
        sum_out.contains("40") && sum_out.contains("60"),
        "{sum_out}"
    );

    let deep_cli =
        Cli::try_parse_from(["arc", "read", &new_path, "--since", &old_path, "--deep"]).unwrap();
    let (deep_out, deep_ok) = act(deep_cli).ok().unwrap();
    assert!(deep_ok, "{deep_out}");
    assert_eq!(deep_out, base_out);

    let filter_conflict = Cli::try_parse_from([
        "arc",
        "read",
        &new_path,
        "--since",
        &old_path,
        "--fields",
        "path,value",
        "--summary",
    ]);
    assert!(filter_conflict.is_err());

    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn is_sig_read_preserves_sig_json_and_does_not_hijack_other_summary_flags() {
    use super::{SummaryMode, is_sig_read};

    let sig_json = Cli::try_parse_from(["arc", "read", "std/wormgear", "--sig", "--json"]).unwrap();
    assert!(is_sig_read(
        sig_json.verb.as_ref().unwrap(),
        SummaryMode::Normal
    ));

    let plain_sum = Cli::try_parse_from(["arc", "read", "std/wormgear", "--summary"]).unwrap();
    assert!(is_sig_read(
        plain_sum.verb.as_ref().unwrap(),
        SummaryMode::Summary
    ));

    for args in [
        vec![
            "arc",
            "read",
            "std/wormgear",
            "--summary",
            "--impact",
            "module",
        ],
        vec![
            "arc",
            "read",
            "std/wormgear",
            "--summary",
            "--card",
            "--llm",
        ],
        vec![
            "arc",
            "read",
            "std/wormgear",
            "--summary",
            "--card",
            "--examples",
        ],
        vec!["arc", "read", "std/wormgear", "--summary", "--deep"],
        vec!["arc", "read", "std/wormgear", "--summary", "--why"],
        vec![
            "arc",
            "read",
            "std/wormgear",
            "--summary",
            "--since",
            "std/gear",
        ],
        vec!["arc", "read", "std/wormgear", "--summary", "--kit"],
        vec!["arc", "read", "std/wormgear", "--summary", "-o", "out.arcl"],
        vec!["arc", "read", "std/wormgear", "--summary", "--steps"],
        vec!["arc", "read", "std/wormgear", "--summary", "--cost"],
        vec!["arc", "read", "std/wormgear", "--summary", "--source"],
        vec!["arc", "read", "std/wormgear", "--summary", "--json"],
    ] {
        let cli = Cli::try_parse_from(&args).unwrap();
        assert!(
            !is_sig_read(cli.verb.as_ref().unwrap(), SummaryMode::Summary),
            "expected is_sig_read=false for {args:?}"
        );
    }

    let direct_llm = Cli::try_parse_from(["arc", "read", "std/wormgear", "--summary"]).unwrap();
    let mut verb_llm = direct_llm.verb.unwrap();
    if let super::Verb::Read { llm, .. } = &mut verb_llm {
        *llm = true;
    }
    assert!(!is_sig_read(&verb_llm, SummaryMode::Summary));

    let direct_examples =
        Cli::try_parse_from(["arc", "read", "std/wormgear", "--summary"]).unwrap();
    let mut verb_examples = direct_examples.verb.unwrap();
    if let super::Verb::Read { examples, .. } = &mut verb_examples {
        *examples = true;
    }
    assert!(!is_sig_read(&verb_examples, SummaryMode::Summary));
}

#[test]
fn a_workspace_file_reads_as_its_own_source() {
    let dir = tempfile::tempdir().expect("dir");
    let file = dir.path().join("own.arcl");
    std::fs::write(&file, "arc 0.1.0\npart a {\n  in d = 1 mm\n}\n").expect("write");
    let path = file.to_string_lossy().into_owned();
    let (text, good) = super::own::source(&path, Some("2:3"), &[])
        .expect("a workspace file")
        .expect("read");
    assert!(good);
    assert_eq!(text, "part a {\n  in d = 1 mm\n");
    assert!(super::own::source("std/none.arcl", None, &[]).is_none());
}

#[test]
fn the_read_tool_prefix_is_not_part_of_the_path() {
    assert_eq!(resolve_design_path("arc:design/a.arcl"), "design/a.arcl");
    assert_eq!(resolve_design_path("arc:std/worm.arcl"), "std/worm.arcl");
}
