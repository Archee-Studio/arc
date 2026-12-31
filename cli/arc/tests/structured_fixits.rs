use arc_cli::{EXIT_OK, run_cli};
use arc_sys::fs::{Fs, MemFs};
use arc_sys::io::json::{JsonVal, parse_json};

const SPLIT_HOUSING_PART: &str = include_str!("data/split_housing.arcl");

const CLEAN_PART: &str = r#"use std.mcad.shape.{cylinder}
use std.paper.{Paper, View}

part Pin() {
    bar = cylinder(d: 40 mm, length: 60 mm)
    cap = cylinder(d: 60 mm, length: 10 mm)
    join cap on bar.end
    paper = Paper { size: "A3", views: [View { from: "front" }] }
}
"#;

fn run(file: &str, source: &str, words: &[&str]) -> Result<(i32, String, String), String> {
    let mut fs = MemFs::new();
    fs.write_atomic(file, source.as_bytes())
        .map_err(|err| format!("write {file}: {err}"))?;
    let args: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
    let out = run_cli(&args, &mut fs);
    Ok((out.exit_code, out.stdout, out.stderr))
}

fn check(cond: bool, msg: impl FnOnce() -> String) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg()) }
}

fn parse(stdout: &str) -> Result<JsonVal, String> {
    parse_json(stdout.trim()).map_err(|err| format!("invalid json: {err}\nraw: {stdout}"))
}

fn check_fixit_schema(item: &JsonVal) -> Result<(), String> {
    for key in [
        "rule",
        "severity",
        "part",
        "view",
        "sheet_mm",
        "crop_box_mm",
        "message",
        "suggested_fix",
    ] {
        check(item.get(key).is_some(), || format!("missing key `{key}` in {item:?}"))?;
    }
    check(
        item.get("rule")
            .and_then(JsonVal::as_str)
            .is_some_and(|s| !s.is_empty()),
        || format!("empty rule in {item:?}"),
    )?;
    check(
        matches!(
            item.get("severity").and_then(JsonVal::as_str),
            Some("note" | "warning" | "error")
        ),
        || format!("unexpected severity in {item:?}"),
    )?;
    check(
        item.get("message")
            .and_then(JsonVal::as_str)
            .is_some_and(|s| !s.is_empty()),
        || format!("empty message in {item:?}"),
    )?;
    check(
        item.get("suggested_fix")
            .and_then(JsonVal::as_str)
            .is_some_and(|s| !s.is_empty()),
        || format!("empty suggested_fix in {item:?}"),
    )
}

#[test]
fn build_json_emits_structured_fixits_for_notes() -> Result<(), String> {
    let (code, stdout, stderr) = run(
        "pin.arcl",
        CLEAN_PART,
        &["build", "pin.arcl", "--emit", "svg", "--format", "json"],
    )?;
    check(code == EXIT_OK, || format!("code={code}, stderr={stderr}"))?;
    let doc = parse(&stdout)?;
    check(doc.get("ok").and_then(JsonVal::as_bool) == Some(true), || {
        format!("ok != true: {stdout}")
    })?;
    check(doc.get("notes").and_then(JsonVal::as_array).is_some(), || {
        format!("missing notes: {stdout}")
    })?;
    check(doc.get("warnings").and_then(JsonVal::as_array).is_some(), || {
        format!("missing warnings: {stdout}")
    })?;
    let fixits = doc
        .get("fixits")
        .and_then(JsonVal::as_array)
        .ok_or_else(|| format!("missing fixits array: {stdout}"))?;
    check(!fixits.is_empty(), || format!("expected format note fixit: {stdout}"))?;
    for item in fixits {
        check_fixit_schema(item)?;
    }
    let has_format = fixits
        .iter()
        .any(|item| item.get("rule").and_then(JsonVal::as_str) == Some("format_limitation"));
    check(has_format, || format!("expected format_limitation fixit in {stdout}"))
}

#[test]
fn build_json_into_emits_structured_fixits() -> Result<(), String> {
    let (code, stdout, stderr) = run(
        "pin.arcl",
        CLEAN_PART,
        &[
            "build",
            "pin.arcl",
            "--emit",
            "svg",
            "--into",
            "out/pin.svg",
            "--format",
            "json",
        ],
    )?;
    check(code == EXIT_OK, || format!("code={code}, stderr={stderr}"))?;
    let doc = parse(&stdout)?;
    check(doc.get("ok").and_then(JsonVal::as_bool) == Some(true), || {
        format!("ok != true: {stdout}")
    })?;
    let fixits = doc
        .get("fixits")
        .and_then(JsonVal::as_array)
        .ok_or_else(|| format!("missing fixits array: {stdout}"))?;
    check(!fixits.is_empty(), || format!("expected fixits in --into json: {stdout}"))?;
    for item in fixits {
        check_fixit_schema(item)?;
    }
    Ok(())
}

#[test]
fn build_text_output_keeps_note_prefix() -> Result<(), String> {
    let (code, stdout, stderr) = run("pin.arcl", CLEAN_PART, &["build", "pin.arcl", "--emit", "svg"])?;
    check(code == EXIT_OK, || format!("code={code}, stderr={stderr}"))?;
    check(stdout.lines().any(|line| line.contains("note:")), || {
        format!("expected backward-compatible note: line in:\n{stdout}")
    })
}

#[test]
fn build_json_emits_crop_box_for_real_sheet_fault() -> Result<(), String> {
    let (code, stdout, stderr) = run(
        "split_housing.arcl",
        SPLIT_HOUSING_PART,
        &["build", "split_housing.arcl", "--emit", "svg", "--format", "json"],
    )?;
    check(code == EXIT_OK, || format!("code={code}, stderr={stderr}"))?;
    let doc = parse(&stdout)?;
    let fixits = doc
        .get("fixits")
        .and_then(JsonVal::as_array)
        .ok_or_else(|| format!("missing fixits array: {stdout}"))?;
    let mut saw_located = false;
    for item in fixits {
        check_fixit_schema(item)?;
        if item.get("rule").and_then(JsonVal::as_str) == Some("open_outline") {
            saw_located = true;
            check(
                item.get("part").and_then(JsonVal::as_str) == Some("split_housing"),
                || format!("expected part=split_housing in {item:?}"),
            )?;
            check(item.get("view").and_then(JsonVal::as_str) == Some("top"), || {
                format!("expected view=top in {item:?}")
            })?;
            let sheet_mm = item
                .get("sheet_mm")
                .and_then(JsonVal::as_array)
                .ok_or_else(|| format!("expected sheet_mm array in {item:?}"))?;
            check(sheet_mm.len() == 2, || format!("sheet_mm len in {item:?}"))?;
            let crop = item
                .get("crop_box_mm")
                .and_then(JsonVal::as_array)
                .ok_or_else(|| format!("expected crop_box_mm array in {item:?}"))?;
            check(crop.len() == 4, || format!("crop_box_mm len in {item:?}"))?;
            let (Some(cx), Some(cy)) = (
                sheet_mm.first().and_then(JsonVal::as_f64),
                sheet_mm.get(1).and_then(JsonVal::as_f64),
            ) else {
                return Err(format!("non-numeric sheet_mm in {item:?}"));
            };
            let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
                crop.first().and_then(JsonVal::as_f64),
                crop.get(1).and_then(JsonVal::as_f64),
                crop.get(2).and_then(JsonVal::as_f64),
                crop.get(3).and_then(JsonVal::as_f64),
            ) else {
                return Err(format!("non-numeric crop_box_mm in {item:?}"));
            };
            check((x1 - x0 - 60.0).abs() < 1e-6, || {
                format!("crop width={}", x1 - x0)
            })?;
            check((y1 - y0 - 60.0).abs() < 1e-6, || {
                format!("crop height={}", y1 - y0)
            })?;
            check(((x0 + x1) * 0.5 - cx).abs() < 1e-6, || {
                format!("crop not centered on x={cx}: [{x0}, {x1}]")
            })?;
            check(((y0 + y1) * 0.5 - cy).abs() < 1e-6, || {
                format!("crop not centered on y={cy}: [{y0}, {y1}]")
            })?;
        }
    }
    check(saw_located, || {
        format!("expected open_outline fixit from split_housing build:\nstdout={stdout}")
    })
}

#[test]
fn build_release_json_refusal_emits_error_fixits() -> Result<(), String> {
    let (code, stdout, _stderr) = run(
        "split_housing.arcl",
        SPLIT_HOUSING_PART,
        &[
            "build",
            "split_housing.arcl",
            "--emit",
            "svg",
            "--release",
            "--format",
            "json",
        ],
    )?;
    let doc = parse(&stdout)?;
    if code != EXIT_OK {
        check(doc.get("ok").and_then(JsonVal::as_bool) == Some(false), || {
            format!("expected ok=false: {stdout}")
        })?;
        let fixits = doc
            .get("fixits")
            .and_then(JsonVal::as_array)
            .ok_or_else(|| format!("missing fixits array on refusal: {stdout}"))?;
        check(!fixits.is_empty(), || format!("expected error fixits: {stdout}"))?;
        for item in fixits {
            check_fixit_schema(item)?;
            check(item.get("severity").and_then(JsonVal::as_str) == Some("error"), || {
                format!("expected error severity in {item:?}")
            })?;
        }
    }
    Ok(())
}
