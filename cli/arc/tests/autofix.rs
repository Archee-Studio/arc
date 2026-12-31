use std::time::Instant;

use arc_cli::{EXIT_OK, run_cli};
use arc_sys::fs::{Fs, MemFs};
use arc_sys::io::json::{JsonVal, parse_json};

fn run_fs(fs: &mut MemFs, words: &[&str]) -> (i32, String, String, u128) {
    let args: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
    let t0 = Instant::now();
    let out = run_cli(&args, fs);
    (out.exit_code, out.stdout, out.stderr, t0.elapsed().as_millis())
}

fn read_text(fs: &MemFs, path: &str) -> Result<String, String> {
    let bytes = fs.read(path).map_err(|err| format!("read {path}: {err}"))?;
    String::from_utf8(bytes).map_err(|err| format!("utf8 {path}: {err}"))
}

fn check(cond: bool, msg: impl FnOnce() -> String) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg()) }
}

fn parse(stdout: &str) -> Result<JsonVal, String> {
    parse_json(stdout.trim()).map_err(|err| format!("invalid json: {err}\nraw: {stdout}"))
}

#[test]
fn check_fix_repairs_messy_llm_file_in_one_call() -> Result<(), String> {
    let messy = r#"use std.mcad.fasteners.bolt.{bolt}
use std.mcad.fasteners.bolt.{bolt}

pub enum Seal {
    Lip,
    Ring,
}

pub fn valid_dia(d: Length) -> Bool {
    return d > 0 mm
}

pub part MessyDemo() {
    assert 30 mm > 0 mm, "positive"
    body = cylinder(diameter: 30 mm, h: 60 mm)
    let seal_kind: Seal = Seal::Lip
    require valid_dia(30 mm) && seal_kind == .Lip, "ok"
}
"#;
    let mut fs = MemFs::new();
    fs.write_atomic("messy.arcl", messy.as_bytes())
        .map_err(|err| format!("write: {err}"))?;

    let (code, stdout, stderr, ms) = run_fs(&mut fs, &["check", "messy.arcl", "--fix", "--format", "json"]);
    check(code == EXIT_OK, || format!("fix code={code}, ms={ms}, stdout={stdout}, stderr={stderr}"))?;
    check(ms < 200, || format!("expected fast fix, got {ms}ms"))?;

    let doc = parse(&stdout)?;
    let fixes = doc
        .get("fixes")
        .and_then(JsonVal::as_array)
        .ok_or_else(|| format!("missing fixes array: {stdout}"))?;
    let saw_pass = |name: &str| {
        fixes.iter().any(|item| {
            item.get("pass").and_then(JsonVal::as_str) == Some(name)
                && item.get("applied").and_then(JsonVal::as_bool) == Some(true)
        })
    };
    for pass in [
        "keyword-alias",
        "enum-shorthand",
        "param-alias",
        "dedup-use",
        "auto-import",
    ] {
        check(saw_pass(pass), || format!("missing applied pass `{pass}` in {stdout}"))?;
    }

    let repaired = read_text(&fs, "messy.arcl")?;
    check(repaired.contains("use std.mcad.shape.{cylinder}"), || format!("missing import:\n{repaired}"))?;
    check(
        repaired.matches("use std.mcad.fasteners.bolt.{bolt}").count() == 1,
        || format!("duplicate use remained:\n{repaired}"),
    )?;
    check(repaired.contains("require 30 mm > 0 mm"), || format!("assert not fixed:\n{repaired}"))?;
    check(!repaired.contains("return d > 0 mm"), || format!("return not stripped:\n{repaired}"))?;
    check(repaired.contains(".Lip"), || format!("enum shorthand not fixed:\n{repaired}"))?;
    check(!repaired.contains("Seal::Lip"), || format!("Seal::Lip remained:\n{repaired}"))?;
    check(
        repaired.contains("cylinder(d: 30 mm, length: 60 mm)"),
        || format!("params not fixed:\n{repaired}"),
    )?;

    let (recheck, rc_out, rc_err, _) = run_fs(&mut fs, &["check", "messy.arcl"]);
    check(recheck == EXIT_OK, || format!("recheck failed: {recheck}, out={rc_out}, err={rc_err}"))
}

#[test]
fn check_fix_dry_run_reports_edits_without_mutating_disk() -> Result<(), String> {
    let messy = r#"use std.mcad.shape.{block}
use std.mcad.shape.{block}

pub enum Seal {
    Lip,
}

pub fn positive(d: Length) -> Bool {
    return d > 0 mm
}

pub part DryDemo() {
    invariant 10 mm > 0 mm, "pos"
    body = cylinder(diameter: 20 mm, height: 40 mm)
    kind: Seal = Seal::Lip
    require positive(10 mm) && kind == .Lip, "ok"
}
"#;
    let mut fs = MemFs::new();
    fs.write_atomic("dry.arcl", messy.as_bytes())
        .map_err(|err| format!("write: {err}"))?;

    let (_code, stdout, _stderr, _) = run_fs(
        &mut fs,
        &["check", "dry.arcl", "--fix", "--dry-run", "--format", "json"],
    );
    let doc = parse(&stdout)?;
    let fixes = doc
        .get("fixes")
        .and_then(JsonVal::as_array)
        .ok_or_else(|| format!("missing fixes array: {stdout}"))?;
    check(!fixes.is_empty(), || format!("expected dry-run fixes: {stdout}"))?;
    for item in fixes {
        check(item.get("applied").and_then(JsonVal::as_bool) == Some(false), || {
            format!("dry-run must set applied=false: {item:?}")
        })?;
    }
    let has_changed = fixes
        .iter()
        .any(|item| item.get("changed").and_then(JsonVal::as_bool) == Some(true));
    check(has_changed, || format!("expected changed=true in dry-run: {stdout}"))?;

    let after = read_text(&fs, "dry.arcl")?;
    check(after == messy, || format!("dry-run mutated file:\n{after}"))
}

#[test]
fn check_fix_preserves_string_literals_and_comments() -> Result<(), String> {
    let comment = concat!("/", "/ assert return cylinder(diameter: 10) Seal::Lip");
    let src = format!(
        "{comment}\n\npub part SafeStr() {{\n    let msg = \"assert return cylinder(diameter: 10) Seal::Lip\"\n    require msg != \"\", \"keep\"\n}}\n"
    );
    let mut fs = MemFs::new();
    fs.write_atomic("safe.arcl", src.as_bytes())
        .map_err(|err| format!("write: {err}"))?;

    let (code, stdout, stderr, _) = run_fs(&mut fs, &["check", "safe.arcl", "--fix"]);
    check(code == EXIT_OK, || format!("code={code}, out={stdout}, err={stderr}"))?;
    let after = read_text(&fs, "safe.arcl")?;
    check(
        after.contains("\"assert return cylinder(diameter: 10) Seal::Lip\""),
        || format!("string literal mutated:\n{after}"),
    )?;
    check(after.contains(comment), || format!("comment mutated:\n{after}"))?;
    check(!after.contains("use std.mcad.shape.{cylinder}"), || {
        format!("false auto-import from string:\n{after}")
    })
}

#[test]
fn check_fix_never_weakens_tier3_require_threshold() -> Result<(), String> {
    let src = r#"pub part WallDemo(wall: Length = 4 mm) {
    require wall >= 10 mm, "wall too thin"
}
"#;
    let mut fs = MemFs::new();
    fs.write_atomic("wall.arcl", src.as_bytes())
        .map_err(|err| format!("write: {err}"))?;

    let (code, stdout, stderr, _) = run_fs(&mut fs, &["check", "wall.arcl", "--fix"]);
    check(code != EXIT_OK, || format!("tier-3 failure must stay failing: out={stdout}, err={stderr}"))?;
    let after = read_text(&fs, "wall.arcl")?;
    check(after.contains("wall >= 10 mm"), || format!("require threshold mutated:\n{after}"))?;
    check(after.contains("wall: Length = 4 mm"), || format!("dimension mutated:\n{after}"))
}

#[test]
fn check_fix_imports_fasteners_and_paper_symbols() -> Result<(), String> {
    let src = r#"pub part SheetDemo() {
    b = bolt(size: .M8, length: 20 mm)
    w = spring_washer(size: .M8)
    n = nut(size: .M8)
    p = taper_pin(d: 6 mm, length: 20 mm)
    c = Cad { title: Title { name: "Demo" }, style: Style {} }
    require true, "ok"
}
"#;
    let mut fs = MemFs::new();
    fs.write_atomic("sheet.arcl", src.as_bytes())
        .map_err(|err| format!("write: {err}"))?;

    let (_code, stdout, _stderr, _) = run_fs(&mut fs, &["check", "sheet.arcl", "--fix", "--format", "json"]);
    let after = read_text(&fs, "sheet.arcl")?;
    for expected in [
        "use std.mcad.fasteners.bolt.{bolt}",
        "use std.mcad.fasteners.nut.{nut}",
        "use std.mcad.fasteners.pin.{taper_pin}",
        "use std.mcad.fasteners.washer.{spring_washer}",
        "use std.paper.sheet.{Cad, Style, Title}",
    ] {
        check(after.contains(expected), || {
            format!("missing `{expected}` in:\n{after}\nstdout={stdout}")
        })?;
    }
    Ok(())
}
