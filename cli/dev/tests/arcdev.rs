use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use arc_dev::audit::{
    filter_staged_candidates, is_generated_content, is_ignored_path, lf_byte_len, normalize_rel,
};
use arc_dev::sig::scan_module_sigs;

static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or(manifest_dir)
}

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_arc-dev")
}

fn run_bin(args: &[&str]) -> Result<Output, std::io::Error> {
    Command::new(bin_path()).args(args).output()
}

fn require(cond: bool, msg: &str) -> TestResult {
    if cond {
        Ok(())
    } else {
        Err(msg.into())
    }
}

fn remove_dir_quietly(path: &Path) {
    if path.exists() {
        drop(std::fs::remove_dir_all(path));
    }
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Result<Self, std::io::Error> {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("arcdev_{label}_{pid}_{id}"));
        remove_dir_quietly(&path);
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    fn write(&self, rel: &str, content: &str) -> Result<PathBuf, std::io::Error> {
        let full = self.path.join(rel);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&full, content)?;
        Ok(full)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        remove_dir_quietly(&self.path);
    }
}

#[test]
fn gen_sig_std_real_repo() -> TestResult {
    let root = repo_root();
    let root_str = root.display().to_string();
    let out1 = run_bin(&["gen-sig", "std", "--root", &root_str])?;
    let out2 = run_bin(&["gen-sig", "std", "--root", &root_str])?;
    require(out1.status.code() == Some(0), "gen-sig std exit 0")?;
    require(out2.status.code() == Some(0), "gen-sig std repeat exit 0")?;
    require(out1.stdout == out2.stdout, "gen-sig std must be deterministic")?;

    let text = String::from_utf8_lossy(&out1.stdout);
    require(text.contains("std.env.ambient.EarthSeaLevel: Ambient"), "missing EarthSeaLevel")?;
    require(text.contains("std.core.ports.PositiveLength = Length require self > 0 m"), "missing PositiveLength")?;
    require(text.contains("std.core.ports.Rotational"), "missing Rotational")?;
    require(
        text.contains("std.mcad.fittings.OilDipstick(")
            && text.contains("[solid] ports: housing:HousingPort"),
        "missing solid metadata and port summary for OilDipstick",
    )?;
    require(
        text.contains("std.mcad.shape.cylinder(") && text.contains("[solid]"),
        "missing solid metadata for cylinder",
    )?;
    require(
        text.contains("std.core.norm.FitCategory {Clearance, Transition, Interference}"),
        "missing FitCategory",
    )?;
    require(text.contains("std.core.ports.compatible_pressure_rating("), "missing rule fn")
}

#[test]
fn gen_sig_pkg_real_repo_and_out_file() -> TestResult {
    let root = repo_root();
    let root_str = root.display().to_string();
    let tmp = TempDir::new("sig_out")?;
    let out_file = tmp.path.join("out").join("pkg.sig");
    let out_str = out_file.display().to_string();

    let out = run_bin(&["gen-sig", "pkg", "--root", &root_str, "--out", &out_str])?;
    require(out.status.code() == Some(0), "gen-sig pkg exit 0")?;
    let text = std::fs::read_to_string(&out_file)?;
    require(
        text.contains("pkg.iso.iso_h7_upper_um(nominal: Length) -> Length"),
        "missing iso_h7_upper_um",
    )?;
    require(text.contains("pkg.asme.ug27_shell_thickness("), "missing ug27_shell_thickness")?;
    require(
        text.contains("pkg.tcvn.tcvn_yield_strength(grade: TcvnSteelGrade) -> Stress"),
        "missing tcvn_yield_strength",
    )?;
    require(
        text.contains("pkg.iso.IsoMechanicalSpec(nominal_dia: Length, general_tol: Length, line_width: Length) per \"ISO 286-2:2010#4.1\""),
        "missing IsoMechanicalSpec",
    )
}

#[test]
fn gen_sig_kits_real_repo() -> TestResult {
    let root = repo_root();
    let root_str = root.display().to_string();
    let out1 = run_bin(&["gen-sig", "kits", "--root", &root_str])?;
    let out2 = run_bin(&["gen-sig", "kits", "--root", &root_str])?;
    require(out1.status.code() == Some(0), "gen-sig kits exit 0")?;
    require(out2.status.code() == Some(0), "gen-sig kits repeat exit 0")?;
    require(out1.stdout == out2.stdout, "gen-sig kits must be deterministic")?;

    let text = String::from_utf8_lossy(&out1.stdout);
    require(
        text.contains("# arc-dev gen-sig kits ("),
        "missing kits header",
    )?;
    require(
        text.contains("kits.gearbox.HousingBase("),
        "missing HousingBase",
    )?;
    require(
        text.contains("kits.gearbox.HousingLid("),
        "missing HousingLid",
    )?;
    require(
        text.contains("kits.gearbox.WormAssembly("),
        "missing WormAssembly",
    )?;
    require(
        text.contains("kits.gearbox.WormHelicalReducer("),
        "missing WormHelicalReducer",
    )?;
    require(
        text.contains("kits.gearbox.ToothPair("),
        "missing ToothPair",
    )
}

#[test]
fn gen_sig_rejects_malformed_pub_without_partial_output() -> TestResult {
    let tmp = TempDir::new("bad_sig")?;
    let _ = tmp.write(
        "std/bad.arcl",
        "pub fn ok_one(a: Length) -> Length { a }\npub widget Broken { }\n",
    )?;
    let out_file = tmp.path.join("should_not_exist.sig");
    let root_str = tmp.path.display().to_string();
    let out_str = out_file.display().to_string();

    let out = run_bin(&["gen-sig", "std", "--root", &root_str, "--out", &out_str])?;
    require(out.status.code() == Some(1), "expected exit 1")?;
    require(!out_file.exists(), "must not emit partial output")?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    require(
        stderr.contains("unrecognized pub declaration kind 'widget'"),
        "expected diagnostic mentioning widget",
    )
}

#[test]
fn scanner_handles_comments_strings_and_all_kinds() -> TestResult {
    let src = "\
// pub bogus Ignored {}
pub part Shaft(d: Length) {
    let msg = \"pub bogus { not a decl }\"
}
pub type Bar = 100000 Pa
pub fn multi(
    a: Length,
    b: Length,
) -> Length
  require a > 0 m, \"positive\" { a + b }
";
    let entries = scan_module_sigs("demo", "demo.arcl", src)?;
    require(entries.len() == 3, "expected 3 entries")?;
    require(
        entries.first().map(|e| e.line.as_str()) == Some("demo.Shaft(d: Length) [spec]"),
        "mismatch Shaft",
    )?;
    require(
        entries.get(1).map(|e| e.line.as_str()) == Some("demo.Bar = 100000 Pa"),
        "mismatch Bar",
    )?;
    require(
        entries.get(2).map(|e| e.line.as_str()) == Some("demo.multi(a: Length, b: Length) -> Length"),
        "mismatch multi",
    )
}

#[test]
fn check_docs_real_repo() -> TestResult {
    let root = repo_root();
    let root_str = root.display().to_string();
    let out = run_bin(&["check-docs", "--root", &root_str])?;
    require(out.status.code() == Some(0), "check-docs real repo exit 0")?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    require(stdout.contains("check-docs: ok"), "expected ok message")
}

#[test]
fn check_docs_catches_all_four_laws() -> TestResult {
    let tmp = TempDir::new("docs_fail")?;
    let _ = tmp.write("docs/lang/big.md", &"a".repeat(20_000))?;
    let _ = tmp.write("docs/arch/art.md", "# Title\n┌─┐\n")?;
    let _ = tmp.write(
        "docs/meta/status.md",
        "---\nstatus: draft\n---\n| Name | Status |\n| --- | --- |\n",
    )?;
    let _ = tmp.write(
        "docs/interfaces/links.md",
        "See [missing](missing.md) and [ok](ok.md).\n",
    )?;
    let _ = tmp.write("docs/interfaces/ok.md", "# OK\n")?;
    let _ = tmp.write("skills/arc/guide.md", "Box │ inside skill.\n")?;

    let root_str = tmp.path.display().to_string();
    let out = run_bin(&["check-docs", "--root", &root_str])?;
    require(out.status.code() == Some(1), "expected exit 1")?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    require(stderr.contains("[max-size]"), "missing max-size")?;
    require(stderr.contains("[no-box-art]"), "missing no-box-art")?;
    require(stderr.contains("[no-status-column]"), "missing no-status-column")?;
    require(
        stderr.contains("[no-status-frontmatter]"),
        "missing no-status-frontmatter",
    )?;
    require(stderr.contains("[broken-link]"), "missing broken-link")?;
    require(stderr.contains("skills/arc/guide.md"), "missing skill doc")
}

#[cfg(unix)]
#[test]
fn check_examples_counts_and_exit_codes() -> TestResult {
    let tmp = TempDir::new("examples")?;
    let _ = tmp.write("fixtures/a.arcl", "")?;
    let _ = tmp.write("fixtures/b.arcl", "")?;
    let root_str = tmp.path.display().to_string();
    let dir_str = tmp.path.join("fixtures").display().to_string();

    let ok = run_bin(&[
        "check-examples",
        "--root",
        &root_str,
        "--dir",
        &dir_str,
        "--arc",
        "/usr/bin/true",
    ])?;
    require(ok.status.code() == Some(0), "expected exit 0")?;
    require(
        String::from_utf8_lossy(&ok.stdout).trim() == "passed=2 failed=0",
        "expected passed=2 failed=0",
    )?;

    let fail = run_bin(&[
        "check-examples",
        "--root",
        &root_str,
        "--dir",
        &dir_str,
        "--arc",
        "/usr/bin/false",
    ])?;
    require(fail.status.code() == Some(1), "expected exit 1")?;
    require(
        String::from_utf8_lossy(&fail.stdout).trim() == "passed=0 failed=2",
        "expected passed=0 failed=2",
    )?;

    let empty = TempDir::new("examples_empty")?;
    let empty_root = empty.path.display().to_string();
    let empty_dir = empty.path.join("fixtures");
    std::fs::create_dir_all(&empty_dir)?;
    let empty_dir_str = empty_dir.display().to_string();
    let zero = run_bin(&[
        "check-examples",
        "--root",
        &empty_root,
        "--dir",
        &empty_dir_str,
        "--arc",
        "/usr/bin/true",
    ])?;
    require(zero.status.code() == Some(1), "empty examples must exit 1")?;
    require(
        String::from_utf8_lossy(&zero.stdout).trim() == "passed=0 failed=0",
        "expected passed=0 failed=0",
    )
}

#[test]
fn audit_size_real_repo_and_budget_failure() -> TestResult {
    let root = repo_root();
    let root_str = root.display().to_string();
    let ok = run_bin(&["audit-size", "--root", &root_str])?;
    require(ok.status.code() == Some(0), "audit-size real repo exit 0")?;
    let stdout = String::from_utf8_lossy(&ok.stdout);
    require(stdout.contains("audit-size:"), "missing summary")?;
    require(stdout.contains("tok"), "missing token column")?;

    let tmp = TempDir::new("audit_fail")?;
    let _ = tmp.write("docs/sample.md", &"x".repeat(400))?;
    let tmp_root = tmp.path.display().to_string();
    let fail = run_bin(&["audit-size", "--root", &tmp_root, "--max-tokens", "50"])?;
    require(fail.status.code() == Some(1), "budget overflow exit 1")?;
    let stderr = String::from_utf8_lossy(&fail.stderr);
    require(stderr.contains("OVER docs/sample.md"), "missing OVER line")
}

#[test]
fn invalid_cli_args_exit_two() -> TestResult {
    let out1 = run_bin(&["gen-sig", "nope"])?;
    require(out1.status.code() == Some(2), "gen-sig nope exit 2")?;
    let out2 = run_bin(&["audit-size", "--max-tokens", "abc"])?;
    require(out2.status.code() == Some(2), "audit-size abc exit 2")?;
    let out3 = run_bin(&["unknown"])?;
    require(out3.status.code() == Some(2), "unknown exit 2")
}

#[test]
fn audit_size_uses_ceil_tokens_matching_maxtok() -> TestResult {
    let tmp = TempDir::new("audit_ceil")?;
    let _ = tmp.write("docs/edge.md", &"x".repeat(201))?;
    let tmp_root = tmp.path.display().to_string();
    let fail = run_bin(&["audit-size", "--root", &tmp_root, "--max-tokens", "50"])?;
    require(fail.status.code() == Some(1), "201 bytes must exceed 50-token budget")?;
    let stderr = String::from_utf8_lossy(&fail.stderr);
    require(stderr.contains("51 tokens"), "expected ceil 51 tokens")
}

#[test]
fn check_docs_ignores_inline_code_and_tilde_fences() -> TestResult {
    let tmp = TempDir::new("docs_code_links")?;
    let _ = tmp.write("docs/ok.md", "# OK\n")?;
    let _ = tmp.write(
        "docs/guide.md",
        concat!(
            "Real [ok](ok.md) and inline `[ex](missing.md)` and ``[ex2](missing2.md)``.\n",
            "~~~markdown\n",
            "[fenced](missing3.md)\n",
            "~~~\n",
            "````markdown\n",
            "```\n",
            "[nested](missing4.md)\n",
            "```\n",
            "````\n",
        ),
    )?;
    let root_str = tmp.path.display().to_string();
    let out = run_bin(&["check-docs", "--root", &root_str])?;
    require(out.status.code() == Some(0), "code-span and fenced links must be ignored")
}

#[test]
fn scanner_handles_raw_strings_with_trailing_backslash() -> TestResult {
    let src = "\
let top = r\"C:\\dir\\\"
pub part Housing(dir: Text = r\"a\\\",) {
    let path = r\"foo\\\"
    let bogus = r\"pub widget Ignored {}\"
}
pub fn label(p: Text = r\"x\\\") -> Text
  require p != \"\" { p }
";
    let entries = scan_module_sigs("demo", "demo.arcl", src)?;
    require(entries.len() == 2, "expected 2 entries")?;
    require(
        entries.first().map(|e| e.line.as_str()) == Some("demo.Housing(dir: Text = r\"a\\\") [spec]"),
        "mismatch Housing",
    )?;
    require(
        entries.get(1).map(|e| e.line.as_str()) == Some("demo.label(p: Text = r\"x\\\") -> Text"),
        "mismatch label",
    )
}

#[cfg(unix)]
#[test]
fn collect_files_skips_symlink_cycles() -> TestResult {
    let tmp = TempDir::new("symlink_cycle")?;
    let real = tmp.write("docs/real.md", "# Real\n")?;
    let loop_link = tmp.path.join("docs/loop");
    std::os::unix::fs::symlink(tmp.path.join("docs"), &loop_link)?;
    let mut found = Vec::new();
    arc_dev::collect_files(&tmp.path.join("docs"), &|p| p.extension().and_then(|e| e.to_str()) == Some("md"), &mut found)?;
    require(found == vec![real], "expected only real.md without following symlink cycle")
}

#[test]
fn audit_staged_filters_generated_ignored_and_checks_git_blobs() -> TestResult {
    require(normalize_rel("./a\\b.rs") == "a/b.rs", "normalize_rel")?;
    require(is_ignored_path("LICENSE") && is_ignored_path("NOTICE") && is_ignored_path("Cargo.lock"), "ignored names")?;
    require(is_ignored_path("./generated/out.rs") && is_ignored_path("foo.generated.rs"), "ignored gen")?;
    require(!is_ignored_path("cli/dev/src/audit.rs"), "source not ignored")?;
    require(is_generated_content(b"# @generated\n") && is_generated_content(b"a\0b"), "generated markers")?;
    require(!is_generated_content(b"fn main() {}\n"), "normal source")?;
    require(lf_byte_len(b"a\r\nb\r\n") == 4, "lf normalization")?;
    let staged = BTreeSet::from(["src/a.rs".to_owned()]);
    let picked = filter_staged_candidates(
        &["./src/a.rs".to_owned(), "src\\a.rs".to_owned(), "unstaged.rs".to_owned()],
        &staged,
    );
    require(picked == vec!["src/a.rs".to_owned()], "filter staged")?;

    let tmp = TempDir::new("staged_git")?;
    let init = Command::new("git").current_dir(&tmp.path).arg("init").output()?;
    require(init.status.success(), "git init")?;
    let _ = tmp.write("big.rs", &format!("{}\n", "x".repeat(220)))?;
    let _ = tmp.write("gen.rs", &format!("// @generated\n{}\n", "x".repeat(220)))?;
    let _ = tmp.write("LICENSE", &"x".repeat(220))?;
    let add = Command::new("git").current_dir(&tmp.path).args(["add", "."]).output()?;
    require(add.status.success(), "git add")?;
    let root_str = tmp.path.display().to_string();
    let blocked = run_bin(&["audit-size", "--root", &root_str, "--max-tokens", "50", "--staged"])?;
    require(blocked.status.code() == Some(1), "staged big.rs must block")?;
    let stderr = String::from_utf8_lossy(&blocked.stderr);
    require(stderr.contains("big.rs") && !stderr.contains("gen.rs") && !stderr.contains("LICENSE"), "only big.rs flagged")?;
    let ok = run_bin(&["audit-size", "--root", &root_str, "--max-tokens", "50", "--staged", "gen.rs", "LICENSE"])?;
    require(ok.status.code() == Some(0), "ignored staged files pass")
}

#[test]
fn check_docs_catches_agent_surface_drift() -> TestResult {
    let tmp = TempDir::new("guide_drift")?;
    let _ = tmp.write("std/core/ports.arcl", "pub port Duct {}\n")?;
    let _ = tmp.write(
        "std/cam/casting.arcl",
        "pub part Mold() { body = cylinder(d: 10 mm, length: 10 mm) }\n",
    )?;
    let _ = tmp.write(
        "cli/arc/src/cmd/skill.rs",
        "pub const SKILL_PAGE_NAMES: [&str; 2] = [\"index\", \"std\"];\nconst PAGE_STD: &str = \"std/core/ports.arcl std/core/ghost.arcl\";\n",
    )?;
    let _ = tmp.write(
        "skills/arc/SKILL.md",
        "Run `arc guide nonexistent` and `arc guide index`.\n",
    )?;
    let _ = tmp.write("skills/arc/std.sig", "std.core.ports.Duct\n")?;

    let root_str = tmp.path.display().to_string();
    let out = run_bin(&["check-docs", "--root", &root_str])?;
    require(out.status.code() == Some(1), "expected drift check exit 1")?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    require(stderr.contains("[guide-drift-page]"), "missing guide-drift-page")?;
    require(stderr.contains("[guide-drift-std]"), "missing guide-drift-std")?;
    require(stderr.contains("[guide-drift-stale-std]"), "missing guide-drift-stale-std")?;
    require(stderr.contains("[guide-drift-sig]"), "missing guide-drift-sig")
}

#[test]
fn sig_reports_solid_and_ports_for_parts() -> TestResult {
    let src = "\
pub part CalcOnly(d: Length = 10 mm) {
    let x = d * 2
    port mounting: Frame
}
pub part SolidPin(d: Length = 10 mm, length: Length = 20 mm) {
    port end: AxialLoad
    body = cylinder(d: d, length: length)
}
pub part JoinedPlug(d: Length = 10 mm) {
    port housing: HousingPort
    a = cylinder(d: d, length: 10 mm)
    b = cylinder(d: d, length: 5 mm)
    join a, b
}
";
    let entries = scan_module_sigs("demo", "demo.arcl", src)?;
    require(entries.len() == 3, "expected 3 entries")?;
    require(
        entries.first().map(|e| e.line.as_str())
            == Some("demo.CalcOnly(d: Length = 10 mm) [spec] ports: mounting:Frame"),
        "mismatch CalcOnly",
    )?;
    require(
        entries.get(1).map(|e| e.line.as_str())
            == Some("demo.SolidPin(d: Length = 10 mm, length: Length = 20 mm) [solid] ports: end:AxialLoad"),
        "mismatch SolidPin",
    )?;
    require(
        entries.get(2).map(|e| e.line.as_str())
            == Some("demo.JoinedPlug(d: Length = 10 mm) [solid] ports: housing:HousingPort"),
        "mismatch JoinedPlug",
    )
}
