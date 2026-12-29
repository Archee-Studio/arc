use arc_cli::{EXIT_FAIL, EXIT_OK, run_cli};
use arc_sys::fs::{Fs, MemFs};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn explain_arc_l008_human_and_json() {
    let mut fs = MemFs::new();
    let human = run_cli(&args(&["check", "--explain", "ARC-L008"]), &mut fs);
    assert_eq!(human.exit_code, EXIT_OK, "stderr: {}", human.stderr);
    assert!(human.stdout.contains("MagicFloatApprox"), "{}", human.stdout);
    assert!(human.stdout.contains("10 / 3"), "{}", human.stdout);

    let json = run_cli(&args(&["check", "--explain", "ARC-L008", "--json"]), &mut fs);
    assert_eq!(json.exit_code, EXIT_OK, "stderr: {}", json.stderr);
    assert!(json.stdout.contains("\"code\":\"ARC-L008\""), "{}", json.stdout);
    assert!(json.stdout.contains("MagicFloatApprox"), "{}", json.stdout);
}

#[test]
fn multi_path_test_aggregates_passed_and_failed() {
    let mut fs = MemFs::new();
    let a = r#"arcl 0.1.0
test "a_one" {
    invariant 1 == 1, "ok"
}
test "a_two" {
    invariant 2 > 1, "ok"
}
"#;
    let b = r#"arcl 0.1.0
test "b_ok" {
    invariant 3 == 3, "ok"
}
test "b_fail" {
    invariant 1 == 2, "boom"
}
"#;
    fs.write_atomic("t/a.arcl", a.as_bytes()).unwrap_or(());
    fs.write_atomic("t/b.arcl", b.as_bytes()).unwrap_or(());

    let human = run_cli(&args(&["test", "t/a.arcl", "t/b.arcl"]), &mut fs);
    assert_eq!(human.exit_code, EXIT_FAIL, "stdout: {}", human.stdout);
    assert!(human.stdout.contains("2 files"), "{}", human.stdout);
    assert!(human.stdout.contains("3 passed, 1 failed"), "{}", human.stdout);
    assert!(human.stdout.contains("t/b.arcl::b_fail"), "{}", human.stdout);

    let json = run_cli(&args(&["test", "t/a.arcl", "t/b.arcl", "--json"]), &mut fs);
    assert_eq!(json.exit_code, EXIT_FAIL);
    assert!(json.stdout.contains("\"files\":2"), "{}", json.stdout);
    assert!(json.stdout.contains("\"passed\":3"), "{}", json.stdout);
    assert!(json.stdout.contains("\"failed\":1"), "{}", json.stdout);

    let filtered = run_cli(
        &args(&["test", "t/a.arcl", "t/b.arcl", "--filter", "a_", "--json"]),
        &mut fs,
    );
    assert_eq!(filtered.exit_code, EXIT_OK, "stdout: {}", filtered.stdout);
    assert!(filtered.stdout.contains("\"passed\":2"), "{}", filtered.stdout);
    assert!(filtered.stdout.contains("\"failed\":0"), "{}", filtered.stdout);

    let c = r#"arcl 0.1.0
test "c_after_fail" {
    invariant 4 == 4, "ok"
}
"#;
    fs.write_atomic("t/c.arcl", c.as_bytes()).unwrap_or(());
    let ff = run_cli(
        &args(&["test", "t/b.arcl", "t/c.arcl", "-x", "--json"]),
        &mut fs,
    );
    assert_eq!(ff.exit_code, EXIT_FAIL);
    assert!(ff.stdout.contains("\"failed\":1"), "{}", ff.stdout);
    assert!(!ff.stdout.contains("c_after_fail"), "{}", ff.stdout);
}

#[test]
fn package_check_and_sibling_resolution_resolve_cross_file_symbols() {
    let mut fs = MemFs::new();
    let lib = r#"arcl 0.1.0
pub port SharedDuct {
    domain: Fluid,
    dir: In,
    effort: Pressure,
    flow: MassFlow,
}
"#;
    let user = r#"arcl 0.1.0
pub part Valve(p: Pressure = 1 MPa given "spec") {
    port inlet: SharedDuct
    invariant p > 0 MPa, "positive"
}
"#;
    fs.write_atomic("pkg/lib.arcl", lib.as_bytes()).unwrap_or(());
    fs.write_atomic("pkg/user.arcl", user.as_bytes()).unwrap_or(());

    let pkg_out = run_cli(&args(&["check", "--package-check", "pkg", "--json"]), &mut fs);
    assert_eq!(pkg_out.exit_code, EXIT_OK, "stderr: {} stdout: {}", pkg_out.stderr, pkg_out.stdout);
    assert!(pkg_out.stdout.contains("\"package_check\":true"), "{}", pkg_out.stdout);
    assert!(pkg_out.stdout.contains("\"ok\":true"), "{}", pkg_out.stdout);
    assert!(pkg_out.stdout.contains("\"parts\":1"), "{}", pkg_out.stdout);
    assert!(pkg_out.stdout.contains("\"ports\":1"), "{}", pkg_out.stdout);

    let auto_out = run_cli(&args(&["check", "pkg/user.arcl", "--json"]), &mut fs);
    assert_eq!(auto_out.exit_code, EXIT_OK, "stderr: {} stdout: {}", auto_out.stderr, auto_out.stdout);
    assert!(auto_out.stdout.contains("\"ok\":true"), "{}", auto_out.stdout);
    assert!(auto_out.stdout.contains("\"siblings\":1"), "{}", auto_out.stdout);

    let dup = r#"arcl 0.1.0
pub port SharedDuct {
    domain: Fluid,
    dir: Out,
    effort: Pressure,
    flow: MassFlow,
}
"#;
    fs.write_atomic("pkg/dup.arcl", dup.as_bytes()).unwrap_or(());
    let dup_out = run_cli(&args(&["check", "--package-check", "pkg"]), &mut fs);
    assert_eq!(dup_out.exit_code, EXIT_FAIL, "stdout: {} stderr: {}", dup_out.stdout, dup_out.stderr);
}
