use arc_cli::args::{Command, parse_cli};
use arc_cli::files::join_path;
use arc_cli::{EXIT_FAIL, EXIT_IO, EXIT_OK, EXIT_USAGE, run_cli};
use arc_sys::fs::{Fs, MemFs};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn usage_errors_respect_json_and_format_json() {
    let mut fs = MemFs::new();

    let bad_global = run_cli(&args(&["--json", "--nonexistent-flag"]), &mut fs);
    assert_eq!(bad_global.exit_code, EXIT_USAGE);
    assert!(bad_global.stdout.is_empty(), "{}", bad_global.stdout);
    assert!(bad_global.stderr.contains("\"ok\":false"), "{}", bad_global.stderr);
    assert!(bad_global.stderr.contains("\"exit_code\":2"), "{}", bad_global.stderr);
    assert!(bad_global.stderr.contains("\"hint\":"), "{}", bad_global.stderr);

    let bad_verb = run_cli(&args(&["check", "--bogus", "--json"]), &mut fs);
    assert_eq!(bad_verb.exit_code, EXIT_USAGE);
    assert!(bad_verb.stderr.contains("\"ok\":false"), "{}", bad_verb.stderr);
    assert!(bad_verb.stderr.contains("\"exit_code\":2"), "{}", bad_verb.stderr);

    let fmt_json = run_cli(&args(&["diff", "only_one.arcl", "--format=json"]), &mut fs);
    assert_eq!(fmt_json.exit_code, EXIT_USAGE);
    assert!(fmt_json.stderr.contains("\"ok\":false"), "{}", fmt_json.stderr);

    let fmt_invalid = run_cli(&args(&["--json", "check", "--format=nope"]), &mut fs);
    assert_eq!(fmt_invalid.exit_code, EXIT_USAGE);
    assert!(fmt_invalid.stderr.contains("\"ok\":false"), "{}", fmt_invalid.stderr);

    let exp_fmt = run_cli(&args(&["build", "missing.arcl", "--into", "out.json"]), &mut fs);
    assert_eq!(exp_fmt.exit_code, EXIT_IO);
    assert!(exp_fmt.stdout.is_empty(), "{}", exp_fmt.stdout);
    assert!(!exp_fmt.stderr.is_empty());

    let explain_json_val = run_cli(&args(&["check", "--explain", "--json"]), &mut fs);
    assert_eq!(explain_json_val.exit_code, EXIT_USAGE);
    assert!(explain_json_val.stdout.is_empty(), "{}", explain_json_val.stdout);
    assert!(explain_json_val.stderr.contains("--json"), "{}", explain_json_val.stderr);
}

#[test]
fn parse_cli_preserves_verb_flag_values_and_double_dash() {
    let parsed_filter = parse_cli(&args(&["test", "--filter", "--json", "a.arcl"]));
    let Ok(pf) = parsed_filter else {
        assert!(parsed_filter.is_ok(), "unexpected err: {parsed_filter:?}");
        return;
    };
    assert!(matches!(
        pf.command,
        Command::Test(ref t) if t.filter.as_deref() == Some("--json")
    ));

    let parsed_explain = parse_cli(&args(&["check", "--explain", "-h"]));
    let Ok(pe) = parsed_explain else {
        assert!(parsed_explain.is_ok(), "unexpected err: {parsed_explain:?}");
        return;
    };
    assert!(matches!(
        pe.command,
        Command::Check { explain: Some(ref c), .. } if c == "-h"
    ));

    let parsed_dd = parse_cli(&args(&["diff", "--strict", "--", "-before.arcl", "-after.arcl"]));
    let Ok(pd) = parsed_dd else {
        assert!(parsed_dd.is_ok(), "unexpected err: {parsed_dd:?}");
        return;
    };
    assert!(matches!(
        pd.command,
        Command::Diff { ref before, ref after, strict: true, .. }
            if before == "-before.arcl" && after == "-after.arcl"
    ));

    let parsed_check_dd = parse_cli(&args(&["check", "--", "--weird.arcl"]));
    let Ok(pc) = parsed_check_dd else {
        assert!(parsed_check_dd.is_ok(), "unexpected err: {parsed_check_dd:?}");
        return;
    };
    assert!(matches!(
        pc.command,
        Command::Check { ref paths, .. } if paths.as_slice() == ["--weird.arcl"]
    ));

    assert!(parse_cli(&args(&["guide", "cli", "extra"])).is_err());
}

#[test]
fn join_path_preserves_root_slash() {
    assert_eq!(join_path("/", "foo.arcl"), "/foo.arcl");
    assert_eq!(join_path("///", "bar.arcl"), "/bar.arcl");
    assert_eq!(join_path(".", "baz.arcl"), "baz.arcl");
    assert_eq!(join_path("", "qux.arcl"), "qux.arcl");
    assert_eq!(join_path("pkg/", "a.arcl"), "pkg/a.arcl");
}

#[test]
fn manifest_matching_ignores_partial_suffix_filenames() {
    let mut fs = MemFs::new();
    let lib = r#"pub port PumpDuct {
    domain: Fluid,
    dir: In,
    effort: Pressure,
    flow: MassFlow,
}
"#;
    let user = r#"pub part Rotor(p: Pressure = 2 MPa per "spec") {
    port inlet: PumpDuct
    require p > 0 MPa, "pos"
}
"#;
    assert!(fs.write_atomic("ws/pump_package.arcl", lib.as_bytes()).is_ok());
    assert!(fs.write_atomic("ws/rotor.arcl", user.as_bytes()).is_ok());

    let pkg_info = run_cli(&args(&["pkg", "info", "ws", "--json"]), &mut fs);
    assert_eq!(pkg_info.exit_code, EXIT_OK, "stderr: {}", pkg_info.stderr);
    assert!(pkg_info.stdout.contains("\"packages\":[]"), "{}", pkg_info.stdout);

    let chk = run_cli(&args(&["check", "./ws/rotor.arcl", "--json"]), &mut fs);
    assert_eq!(chk.exit_code, EXIT_OK, "stderr: {} stdout: {}", chk.stderr, chk.stdout);
    assert!(chk.stdout.contains("\"siblings\":1"), "{}", chk.stdout);

    let grouped = run_cli(
        &args(&["check", "--package-check", "./ws/pump_package.arcl", "ws/rotor.arcl", "--json"]),
        &mut fs,
    );
    assert_eq!(grouped.exit_code, EXIT_OK, "stderr: {} stdout: {}", grouped.stderr, grouped.stdout);
    assert!(grouped.stdout.contains("\"parts\":1"), "{}", grouped.stdout);
    assert!(grouped.stdout.contains("\"ports\":1"), "{}", grouped.stdout);
}

#[test]
fn a_dot_in_the_folder_name_is_not_the_ending_of_the_file() {
    let mut fs = MemFs::new();
    let src = "use std.mcad.shape.{cylinder}\n\npub part P() {\n    pin = cylinder(10 mm, 30 mm)\n}\n";
    assert!(fs.write_atomic("dir.v1/model", src.as_bytes()).is_ok());

    let res = run_cli(&args(&["build", "dir.v1/model", "--into", "dir.v1/model"]), &mut fs);
    assert_eq!(res.exit_code, EXIT_USAGE, "stdout: {}", res.stdout);
    assert!(res.stderr.contains("the file name has no ending"), "{}", res.stderr);
}

#[test]
fn pkg_and_cache_validate_action_before_fs_or_store() {
    let mut fs = MemFs::new();

    let bad_pkg = run_cli(&args(&["pkg", "bogus", "missing_dir"]), &mut fs);
    assert_eq!(bad_pkg.exit_code, EXIT_USAGE);
    assert!(bad_pkg.stderr.contains("unknown `pkg` subcommand"), "{}", bad_pkg.stderr);

    let why_missing = run_cli(&args(&["pkg", "why"]), &mut fs);
    assert_eq!(why_missing.exit_code, EXIT_USAGE);
    assert!(why_missing.stderr.contains("requires a package name"), "{}", why_missing.stderr);

    let manifest = "package {\n    name = \"ver_pkg\",\n    version = \"1.2.3.4\",\n    deps = [],\n}\n";
    assert!(fs.write_atomic("vws/package.arcl", manifest.as_bytes()).is_ok());
    let info = run_cli(&args(&["pkg", "info", "vws", "--json"]), &mut fs);
    assert_eq!(info.exit_code, EXIT_OK, "stderr: {}", info.stderr);
    assert!(info.stdout.contains("\"version\":\"0.1.0\""), "{}", info.stdout);
}

#[test]
fn verify_json_on_zero_stress_or_minimal_is_valid_json() {
    let mut fs = MemFs::new();
    let src = "pub part BadSyntax( {\n";
    assert!(fs.write_atomic("bad.arcl", src.as_bytes()).is_ok());
    let res = run_cli(&args(&["test", "bad.arcl", "--json"]), &mut fs);
    assert_eq!(res.exit_code, EXIT_FAIL);
    assert!(res.stdout.contains("\"ok\":false"), "{}", res.stdout);
    assert!(!res.stdout.contains("NaN"));
    assert!(!res.stdout.contains("inf"));
}

#[test]
fn build_emit_typst_and_latex_work_on_drawable_design() {
    let mut fs = MemFs::new();
    let src = "use std.mcad.shape.{block}\n\npub part Housing(wall: Length = 4 mm per \"spec\") {\n    require wall >= 2 mm, \"min wall\"\n}\n";
    assert!(fs.write_atomic("drawn.arcl", src.as_bytes()).is_ok());
    let out = run_cli(
        &args(&["build", "drawn.arcl", "--emit", "typst,latex", "-o", "out"]),
        &mut fs,
    );
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    assert!(fs.exists("out/drawn.typ").unwrap_or(false));
    assert!(fs.exists("out/drawn.tex").unwrap_or(false));
}
