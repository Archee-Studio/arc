use arc_cli::cmd::diff::EXIT_BREAKING;
use arc_cli::{EXIT_OK, EXIT_USAGE, run_cli};
use arc_sys::fs::{Fs, MemFs};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn write_file(fs: &mut MemFs, path: &str, content: &str) {
    assert!(fs.write_atomic(path, content.as_bytes()).is_ok());
}

const REV_A: &str = r#"arcl 0.1.0

pub part Housing(wall: Length = 12 mm given "envelope") {
    let material = "Al6061-T6"
    let mass = 2.5 kg
    let bore = 40 mm +- 0.05 mm per "ISO 286-2:2010#Table-1"
    invariant wall >= 6 mm, "minimum wall thickness"
}

pub part Fastener() {
    let material = "A4-80"
    let mass = 0.04 kg
}
"#;

const REV_B_TIGHTENED: &str = r#"arcl 0.1.0

pub part Housing(wall: Length = 12 mm given "envelope") {
    let material = "Al6061-T6"
    let mass = 2.5 kg
    let bore = 40 mm +- 0.02 mm per "ISO 286-2:2010#Table-1"
    invariant wall >= 6 mm, "minimum wall thickness"
}

pub part Fastener() {
    let material = "A4-80"
    let mass = 0.04 kg
}
"#;

const REV_B_LOOSENED: &str = r#"arcl 0.1.0

pub part Housing(wall: Length = 12 mm given "envelope") {
    let material = "Al6061-T6"
    let mass = 2.5 kg
    let bore = 40 mm +- 0.10 mm per "ISO 286-2:2010#Table-1"
    invariant wall >= 6 mm, "minimum wall thickness"
}

pub part Fastener() {
    let material = "A4-80"
    let mass = 0.04 kg
}
"#;

const REV_B_REMOVED_PART: &str = r#"arcl 0.1.0

pub part Housing(wall: Length = 12 mm given "envelope") {
    let material = "Al6061-T6"
    let mass = 2.5 kg
    let bore = 40 mm +- 0.05 mm per "ISO 286-2:2010#Table-1"
    invariant wall >= 6 mm, "minimum wall thickness"
}
"#;

const REV_B_ADDED_PART: &str = r#"arcl 0.1.0

pub part Housing(wall: Length = 12 mm given "envelope") {
    let material = "Al6061-T6"
    let mass = 2.5 kg
    let bore = 40 mm +- 0.05 mm per "ISO 286-2:2010#Table-1"
    invariant wall >= 6 mm, "minimum wall thickness"
}

pub part Fastener() {
    let material = "A4-80"
    let mass = 0.04 kg
}

pub part Gasket() {
    let material = "PTFE"
    let mass = 0.02 kg
}
"#;

const DOSSIER_MODEL: &str = r#"arcl 0.1.0

pub part SealRing() {
    let material = "316L"
    let mass = 0.15 kg
}

pub part ValveBody(p: Pressure = 10 MPa given "customer spec") {
    let material = "Al6061-T6"
    let mass = 3.2 kg
    let bore = 40 mm +- 0.05 mm per "ISO 286-2:2010#Table-1"
    let allowance = 2 mm assumed "initial sizing margin"
    let seal = SealRing()
    invariant p > 0 MPa per "ASME B31-3:2022#304.1", "positive operating pressure"
    invariant allowance > 5 mm, "conservative allowance check"
}
"#;

#[test]
fn diff_identical_models_reports_zero_changes() {
    let mut fs = MemFs::new();
    write_file(&mut fs, "a.arcl", REV_A);
    write_file(&mut fs, "b.arcl", REV_A);

    let text = run_cli(&args(&["diff", "a.arcl", "b.arcl", "--strict"]), &mut fs);
    assert_eq!(text.exit_code, EXIT_OK, "stderr: {}", text.stderr);
    assert!(text.stdout.contains("0 change(s)"), "{}", text.stdout);
    assert!(
        text.stdout.contains("no engineering changes"),
        "{}",
        text.stdout
    );

    let json = run_cli(
        &args(&["diff", "a.arcl", "b.arcl", "--strict", "--json"]),
        &mut fs,
    );
    assert_eq!(json.exit_code, EXIT_OK, "stderr: {}", json.stderr);
    assert!(json.stdout.contains("\"identical\":true"), "{}", json.stdout);
    assert!(
        json.stdout.contains("\"breaking_count\":0"),
        "{}",
        json.stdout
    );
    assert!(json.stdout.contains("\"changes\":[]"), "{}", json.stdout);
}

#[test]
fn diff_tightened_tolerance_is_breaking_and_strict_exits_3() {
    let mut fs = MemFs::new();
    write_file(&mut fs, "before.arcl", REV_A);
    write_file(&mut fs, "after.arcl", REV_B_TIGHTENED);

    let relaxed = run_cli(&args(&["diff", "before.arcl", "after.arcl"]), &mut fs);
    assert_eq!(relaxed.exit_code, EXIT_OK, "stderr: {}", relaxed.stderr);
    assert!(relaxed.stdout.contains("[BREAKING]"), "{}", relaxed.stdout);
    assert!(
        relaxed.stdout.contains("tolerance tightened"),
        "{}",
        relaxed.stdout
    );

    let strict = run_cli(
        &args(&["diff", "before.arcl", "after.arcl", "--strict"]),
        &mut fs,
    );
    assert_eq!(strict.exit_code, EXIT_BREAKING, "stdout: {}", strict.stdout);
    assert!(strict.stderr.contains("--strict"), "{}", strict.stderr);

    let json = run_cli(
        &args(&["diff", "before.arcl", "after.arcl", "--strict", "--json"]),
        &mut fs,
    );
    assert_eq!(json.exit_code, EXIT_BREAKING, "stdout: {}", json.stdout);
    assert!(json.stdout.contains("\"ok\":false"), "{}", json.stdout);
    assert!(
        json.stdout.contains("\"breaking_count\":1"),
        "{}",
        json.stdout
    );
    assert!(
        json.stdout.contains("\"severity\":\"BREAKING\""),
        "{}",
        json.stdout
    );
}

#[test]
fn diff_removed_part_is_breaking_and_added_part_is_additive() {
    let mut fs = MemFs::new();
    write_file(&mut fs, "before.arcl", REV_A);
    write_file(&mut fs, "removed.arcl", REV_B_REMOVED_PART);
    write_file(&mut fs, "added.arcl", REV_B_ADDED_PART);

    let rem = run_cli(
        &args(&["diff", "before.arcl", "removed.arcl", "--strict"]),
        &mut fs,
    );
    assert_eq!(rem.exit_code, EXIT_BREAKING, "stdout: {}", rem.stdout);
    assert!(rem.stdout.contains("Fastener"), "{}", rem.stdout);
    assert!(rem.stdout.contains("part removed"), "{}", rem.stdout);

    let add = run_cli(
        &args(&["diff", "before.arcl", "added.arcl", "--strict"]),
        &mut fs,
    );
    assert_eq!(add.exit_code, EXIT_OK, "stdout: {}", add.stdout);
    assert!(add.stdout.contains("[ADDITIVE]"), "{}", add.stdout);
    assert!(add.stdout.contains("Gasket"), "{}", add.stdout);
    assert!(add.stdout.contains("part added"), "{}", add.stdout);
}

#[test]
fn diff_loosened_tolerance_is_info_and_strict_passes() {
    let mut fs = MemFs::new();
    write_file(&mut fs, "before.arcl", REV_A);
    write_file(&mut fs, "after.arcl", REV_B_LOOSENED);

    let out = run_cli(
        &args(&["diff", "before.arcl", "after.arcl", "--strict", "--json"]),
        &mut fs,
    );
    assert_eq!(out.exit_code, EXIT_OK, "stdout: {}", out.stdout);
    assert!(
        out.stdout.contains("\"breaking_count\":0"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("\"info_count\":1"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("tolerance loosened"),
        "{}",
        out.stdout
    );
}

#[test]
fn diff_usage_errors_return_exit_2() {
    let mut fs = MemFs::new();
    let missing_after = run_cli(&args(&["diff", "only_one.arcl"]), &mut fs);
    assert_eq!(missing_after.exit_code, EXIT_USAGE);

    let unknown_flag = run_cli(
        &args(&["diff", "a.arcl", "b.arcl", "--nope"]),
        &mut fs,
    );
    assert_eq!(unknown_flag.exit_code, EXIT_USAGE);
}

#[test]
fn build_emit_typst_dossier_populates_model_and_disclosures() {
    let mut fs = MemFs::new();
    write_file(&mut fs, "valve.arcl", DOSSIER_MODEL);

    let out = run_cli(
        &args(&["build", "valve.arcl", "--emit", "typst", "-o", "out"]),
        &mut fs,
    );
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    let typ = String::from_utf8(fs.read("out/valve.typ").unwrap_or_default()).unwrap_or_default();
    assert!(typ.contains("#set document("), "{typ}");
    assert!(typ.contains("ValveBody"), "{typ}");
    assert!(typ.contains("INV-01"), "{typ}");
    assert!(typ.contains("INV-02"), "{typ}");
    assert!(typ.contains("*PASS*"), "{typ}");
    assert!(typ.contains("*FAIL*"), "{typ}");
    assert!(typ.contains("ISO 286-2:2010"), "{typ}");
    assert!(typ.contains("ASME B31-3:2022"), "{typ}");
    assert!(typ.contains("Bill of Materials"), "{typ}");
    assert!(typ.contains("SealRing"), "{typ}");
    assert!(typ.contains("Al6061-T6"), "{typ}");
    assert!(typ.contains("not\\_checked"), "{typ}");
    assert!(typ.contains("unsettled assumption"), "{typ}");
}

#[test]
fn build_emit_latex_dossier_populates_model_and_disclosures() {
    let mut fs = MemFs::new();
    write_file(&mut fs, "valve.arcl", DOSSIER_MODEL);

    let out = run_cli(
        &args(&["build", "valve.arcl", "--emit", "latex", "-o", "out"]),
        &mut fs,
    );
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    let tex = String::from_utf8(fs.read("out/valve.tex").unwrap_or_default()).unwrap_or_default();
    assert!(tex.contains("\\documentclass"), "{tex}");
    assert!(tex.contains("\\begin{document}"), "{tex}");
    assert!(tex.contains("\\end{document}"), "{tex}");
    assert!(tex.contains("\\begin{equation}"), "{tex}");
    assert!(tex.contains("ValveBody"), "{tex}");
    assert!(tex.contains("INV-01"), "{tex}");
    assert!(tex.contains("INV-02"), "{tex}");
    assert!(tex.contains("\\textbf{PASS}"), "{tex}");
    assert!(tex.contains("\\textbf{FAIL}"), "{tex}");
    assert!(tex.contains("ISO 286-2:2010"), "{tex}");
    assert!(tex.contains("ASME B31-3:2022"), "{tex}");
    assert!(tex.contains("\\section{Bill of Materials}"), "{tex}");
    assert!(tex.contains("SealRing"), "{tex}");
    assert!(tex.contains("not\\_checked"), "{tex}");
    assert!(tex.contains("unsettled assumption"), "{tex}");
}

#[test]
fn build_emit_typst_and_latex_together_on_minimal_part() {
    let mut fs = MemFs::new();
    let src = "arcl 0.1.0\n\npub part Spacer() {\n    let thickness = 4 mm\n    invariant thickness > 0 mm, \"positive\"\n}\n";
    write_file(&mut fs, "spacer.arcl", src);

    let out = run_cli(
        &args(&["build", "spacer.arcl", "--emit", "typst,latex", "-o", "dist"]),
        &mut fs,
    );
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    assert!(fs.exists("dist/spacer.typ").unwrap_or(false));
    assert!(fs.exists("dist/spacer.tex").unwrap_or(false));
}
