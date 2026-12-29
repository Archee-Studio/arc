use arc_cli::args::{Command, parse_cli};
use arc_cli::files::collect_arcl_files;
use arc_cli::{EXIT_OK, EXIT_USAGE, run_cli};
use arc_sys::fs::{Fs, MemFs};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn rewrite_accepts_equals_flag_syntax() {
    let parsed = parse_cli(&args(&[
        "rewrite",
        "seal.arcl",
        "--pass=pin-norm",
        "--body=ISO",
        "--code=286-2",
        "--edition=2010",
        "--dry-run",
    ]));
    let Ok(cli) = parsed else {
        assert!(parsed.is_ok(), "unexpected parse error: {parsed:?}");
        return;
    };
    assert!(matches!(
        cli.command,
        Command::Rewrite {
            ref file,
            ref pass,
            body: Some(ref body),
            code: Some(ref code),
            edition: Some(ref edition),
            dry_run: true,
            apply: false,
            ..
        } if file == "seal.arcl"
            && pass == "pin-norm"
            && body == "ISO"
            && code == "286-2"
            && edition == "2010"
    ));

    let renamed = parse_cli(&args(&[
        "rewrite",
        "a.arcl",
        "--pass=rename",
        "--from=old_name",
        "--to=new_name",
        "--apply",
    ]));
    let Ok(rcli) = renamed else {
        assert!(renamed.is_ok(), "unexpected parse error: {renamed:?}");
        return;
    };
    assert!(matches!(
        rcli.command,
        Command::Rewrite {
            ref pass,
            from: Some(ref from),
            to: Some(ref to),
            apply: true,
            ..
        } if pass == "rename" && from == "old_name" && to == "new_name"
    ));

    let settled = parse_cli(&args(&[
        "rewrite",
        "a.arcl",
        "--pass=settle-assumption",
        "--binding=wall",
        "--origin=given \"spec\"",
    ]));
    let Ok(scli) = settled else {
        assert!(settled.is_ok(), "unexpected parse error: {settled:?}");
        return;
    };
    assert!(matches!(
        scli.command,
        Command::Rewrite {
            ref pass,
            binding: Some(ref binding),
            origin: Some(ref origin),
            ..
        } if pass == "settle-assumption" && binding == "wall" && origin == "given \"spec\""
    ));
}

#[test]
fn pkg_info_and_lock_scope_to_positional_path_and_reject_extras() {
    let mut fs = MemFs::new();
    let m1 = "arcl 0.1.0\n\npackage {\n    name = \"alpha\",\n    version = \"0.1.0\",\n    deps = [],\n}\n";
    let m2 = "arcl 0.1.0\n\npackage {\n    name = \"beta\",\n    version = \"0.2.0\",\n    deps = [],\n}\n";
    assert!(fs.write_atomic("ws1/package.arcl", m1.as_bytes()).is_ok());
    assert!(fs.write_atomic("ws2/package.arcl", m2.as_bytes()).is_ok());

    let info = run_cli(&args(&["pkg", "info", "ws1", "--json"]), &mut fs);
    assert_eq!(info.exit_code, EXIT_OK, "stderr: {}", info.stderr);
    assert!(info.stdout.contains("\"name\":\"alpha\""), "{}", info.stdout);
    assert!(!info.stdout.contains("\"name\":\"beta\""), "{}", info.stdout);

    let missing = run_cli(&args(&["pkg", "info", "no_such_dir"]), &mut fs);
    assert_eq!(missing.exit_code, EXIT_USAGE);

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
    let lib = r#"arcl 0.1.0
pub port FlowPort {
    domain: Fluid,
    dir: In,
    effort: Pressure,
    flow: MassFlow,
}
"#;
    let user = r#"arcl 0.1.0
pub part Valve(p: Pressure = 2 MPa given "spec") {
    port inlet: FlowPort
    invariant p > 0 MPa, "pos"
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
