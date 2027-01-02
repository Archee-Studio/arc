use arc_cli::args::{Command, parse_cli};
use arc_cli::files::collect_arcl_files;
use arc_cli::{EXIT_IO, EXIT_OK, EXIT_USAGE, run_cli};
use arc_sys::fs::{Fs, MemFs};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn check_fix_accepts_equals_flag_syntax() {
    let parsed = parse_cli(&args(&[
        "check",
        "seal.arcl",
        "--fix",
        "--body=ISO",
        "--code=286-2",
        "--edition=2010",
        "--dry-run",
    ]));
    let Ok(cli) = parsed else {
        assert!(parsed.is_ok(), "unexpected parse error: {parsed:?}");
        return;
    };
    let Command::Check { paths, fix: Some(fix), .. } = cli.command else {
        assert!(matches!(cli.command, Command::Check { fix: Some(_), .. }));
        return;
    };
    assert_eq!(paths, ["seal.arcl"]);
    assert_eq!(fix.body.as_deref(), Some("ISO"));
    assert_eq!(fix.code.as_deref(), Some("286-2"));
    assert_eq!(fix.edition.as_deref(), Some("2010"));
    assert!(fix.dry_run);
}

#[test]
fn pkg_info_and_lock_scope_to_positional_path_and_reject_extras() {
    let mut fs = MemFs::new();
    let m1 = "package {\n    name = \"alpha\",\n    version = \"0.1.0\",\n    deps = [],\n}\n";
    let m2 = "package {\n    name = \"beta\",\n    version = \"0.2.0\",\n    deps = [],\n}\n";
    assert!(fs.write_atomic("ws1/package.arcl", m1.as_bytes()).is_ok());
    assert!(fs.write_atomic("ws2/package.arcl", m2.as_bytes()).is_ok());

    let info = run_cli(&args(&["pkg", "info", "ws1", "--json"]), &mut fs);
    assert_eq!(info.exit_code, EXIT_OK, "stderr: {}", info.stderr);
    assert!(info.stdout.contains("\"name\":\"alpha\""), "{}", info.stdout);
    assert!(!info.stdout.contains("\"name\":\"beta\""), "{}", info.stdout);

    let missing = run_cli(&args(&["pkg", "info", "no_such_dir"]), &mut fs);
    assert_eq!(missing.exit_code, EXIT_IO);

    let locked = run_cli(&args(&["pkg", "lock", "ws1"]), &mut fs);
    assert_eq!(locked.exit_code, EXIT_OK, "stderr: {}", locked.stderr);
    assert!(fs.exists("ws1/arc.lock").unwrap_or(false));
    assert!(!fs.exists("arc.lock").unwrap_or(true));

    assert!(parse_cli(&args(&["pkg", "info", "ws1", "extra"])).is_err());
    assert!(parse_cli(&args(&["pkg", "info", "--path", "ws1", "extra"])).is_err());
    assert!(parse_cli(&args(&["pkg", "why", "dep", "ws1", "extra"])).is_err());
}

#[test]
fn new_workspace_sanitizes_hyphenated_ident_and_escapes_name() {
    let mut fs = MemFs::new();
    let res = run_cli(&args(&["new", "my-pump", "--workspace"]), &mut fs);
    assert_eq!(res.exit_code, EXIT_OK, "stderr: {}", res.stderr);
    let ws_src = String::from_utf8(fs.read("my-pump/workspace.arcl").unwrap_or_default()).unwrap_or_default();
    assert!(ws_src.contains("workspace my_pump {"), "{ws_src}");
    assert!(ws_src.contains("name: \"my-pump\""), "{ws_src}");

    let chk = run_cli(&args(&["check", "my-pump/workspace.arcl"]), &mut fs);
    assert_eq!(chk.exit_code, EXIT_OK, "stderr: {}", chk.stderr);

    let quoted = run_cli(&args(&["new", "qproj", "--name", "a\"b"]), &mut fs);
    assert_eq!(quoted.exit_code, EXIT_OK, "stderr: {}", quoted.stderr);
    let pkg_src = String::from_utf8(fs.read("qproj/package.arcl").unwrap_or_default()).unwrap_or_default();
    assert!(pkg_src.contains("name: \"a\\\"b\""), "{pkg_src}");
    let qchk = run_cli(&args(&["check", "qproj/package.arcl"]), &mut fs);
    assert_eq!(qchk.exit_code, EXIT_OK, "stderr: {}", qchk.stderr);
}

#[test]
fn check_and_collect_deduplicate_dot_slash_and_mixed_paths() {
    let mut fs = MemFs::new();
    let lib = r#"pub port FlowPort {
    domain: Fluid,
    dir: In,
    effort: Pressure,
    flow: MassFlow,
}
"#;
    let user = r#"pub part Valve(p: Pressure = 2 MPa per "spec") {
    port inlet: FlowPort
    require p > 0 MPa, "pos"
}
"#;
    assert!(fs.write_atomic("ws/lib.arcl", lib.as_bytes()).is_ok());
    assert!(fs.write_atomic("ws/valve.arcl", user.as_bytes()).is_ok());

    let collected = collect_arcl_files(&fs, &args(&["./ws/lib.arcl", "ws/lib.arcl"]));
    let Ok(list) = collected else {
        assert!(collected.is_ok(), "unexpected err: {collected:?}");
        return;
    };
    assert_eq!(list.len(), 1, "list: {list:?}");

    let chk = run_cli(
        &args(&["check", "./ws/lib.arcl", "ws/valve.arcl", "--json"]),
        &mut fs,
    );
    assert_eq!(chk.exit_code, EXIT_OK, "stderr: {} stdout: {}", chk.stderr, chk.stdout);
    assert!(chk.stdout.contains("\"siblings\":1"), "{}", chk.stdout);

    let pkg_chk = run_cli(
        &args(&["check", "--package-check", "./ws/lib.arcl", "ws/lib.arcl", "ws/valve.arcl", "--json"]),
        &mut fs,
    );
    assert_eq!(pkg_chk.exit_code, EXIT_OK, "stderr: {} stdout: {}", pkg_chk.stderr, pkg_chk.stdout);
    assert!(pkg_chk.stdout.contains("\"parts\":1"), "{}", pkg_chk.stdout);
}

#[test]
fn output_paths_outside_workspace_are_rejected_before_loading() {
    let mut fs = MemFs::new();
    assert!(fs.write_atomic("bad.arcl", b"pub part Broken( {\n").is_ok());

    for (cmd, bad_path) in [
        (&["build", "missing.arcl", "--emit", "png,pdf", "-o", "../escape"][..], "../escape"),
        (&["build", "missing.arcl", "--emit", "bom", "-o", "/tmp/escape"][..], "/tmp/escape"),
        (&["build", "missing.arcl", "--emit", "bom", "-o", "../../outputs"][..], "../../outputs"),
        (&["build", "bad.arcl", "--emit", "bom", "-o", "../escape"][..], "../escape"),
        (&["build", "missing.arcl", "--into", "../out.step"][..], "../out.step"),
        (&["build", "missing.arcl", "--emit", "air", "-o", "/tmp/out.air"][..], "/tmp/out.air"),
        (&["show", "missing.arcl", "--unfold", "-o", "../out"][..], "../out"),
        (&["show", "missing.arcl", "--unfold", "-o", "/tmp/out"][..], "/tmp/out"),
        (&["build", "missing.step", "--to", "arcl", "-o", "../out.arcl"][..], "../out.arcl"),
    ] {
        let out = run_cli(&args(cmd), &mut fs);
        assert_eq!(out.exit_code, EXIT_USAGE, "{cmd:?}: stdout={} stderr={}", out.stdout, out.stderr);
        let want = format!("path escape rejected: '{bad_path}'; run arc from the workspace root with a workspace-relative -o path");
        assert!(out.stderr.contains(&want), "{cmd:?}: {}", out.stderr);
        assert!(!out.stderr.contains("missing file"), "{cmd:?}: {}", out.stderr);
    }

    let json_out = run_cli(&args(&["build", "missing.arcl", "-o", "../escape", "--json"]), &mut fs);
    assert_eq!(json_out.exit_code, EXIT_USAGE);
    assert!(json_out.stderr.contains("path escape rejected: '../escape'"), "{}", json_out.stderr);

    let ok_rel = run_cli(&args(&["build", "missing.arcl", "-o", "out"]), &mut fs);
    assert_eq!(ok_rel.exit_code, EXIT_IO);
    assert!(ok_rel.stderr.contains("missing file"), "{}", ok_rel.stderr);
}
