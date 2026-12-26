use std::fs;
use std::path::Path;
use std::process::Command;

use arc::{
    LoadedProject, MemoryStore, NeedOrigin, NeedStatus, Record, SolveMode, SpecScope,
    check_needs_scoped,
};
use arc_design::bundled;
use arc_rules::judge;
use arc_syntax::Source;
use tempfile::TempDir;

struct Bracket {
    lo: f64,
    hi: f64,
    b: f64,
    h: f64,
    t1: f64,
    t2: f64,
}

const BRACKETS: [Bracket; 19] = [
    Bracket {
        lo: 6.0,
        hi: 8.0,
        b: 2.0,
        h: 2.0,
        t1: 1.2,
        t2: 1.0,
    },
    Bracket {
        lo: 8.0,
        hi: 10.0,
        b: 3.0,
        h: 3.0,
        t1: 1.8,
        t2: 1.4,
    },
    Bracket {
        lo: 10.0,
        hi: 12.0,
        b: 4.0,
        h: 4.0,
        t1: 2.5,
        t2: 1.8,
    },
    Bracket {
        lo: 12.0,
        hi: 17.0,
        b: 5.0,
        h: 5.0,
        t1: 3.0,
        t2: 2.3,
    },
    Bracket {
        lo: 17.0,
        hi: 22.0,
        b: 6.0,
        h: 6.0,
        t1: 3.5,
        t2: 2.8,
    },
    Bracket {
        lo: 22.0,
        hi: 30.0,
        b: 8.0,
        h: 7.0,
        t1: 4.0,
        t2: 3.3,
    },
    Bracket {
        lo: 30.0,
        hi: 38.0,
        b: 10.0,
        h: 8.0,
        t1: 5.0,
        t2: 3.3,
    },
    Bracket {
        lo: 38.0,
        hi: 44.0,
        b: 12.0,
        h: 8.0,
        t1: 5.0,
        t2: 3.3,
    },
    Bracket {
        lo: 44.0,
        hi: 50.0,
        b: 14.0,
        h: 9.0,
        t1: 5.5,
        t2: 3.8,
    },
    Bracket {
        lo: 50.0,
        hi: 58.0,
        b: 16.0,
        h: 10.0,
        t1: 6.0,
        t2: 4.3,
    },
    Bracket {
        lo: 58.0,
        hi: 65.0,
        b: 18.0,
        h: 11.0,
        t1: 7.0,
        t2: 4.4,
    },
    Bracket {
        lo: 65.0,
        hi: 75.0,
        b: 20.0,
        h: 12.0,
        t1: 7.5,
        t2: 4.9,
    },
    Bracket {
        lo: 75.0,
        hi: 85.0,
        b: 22.0,
        h: 14.0,
        t1: 9.0,
        t2: 5.4,
    },
    Bracket {
        lo: 85.0,
        hi: 95.0,
        b: 25.0,
        h: 14.0,
        t1: 9.0,
        t2: 5.4,
    },
    Bracket {
        lo: 95.0,
        hi: 110.0,
        b: 28.0,
        h: 16.0,
        t1: 10.0,
        t2: 6.4,
    },
    Bracket {
        lo: 110.0,
        hi: 130.0,
        b: 32.0,
        h: 18.0,
        t1: 11.0,
        t2: 7.4,
    },
    Bracket {
        lo: 130.0,
        hi: 150.0,
        b: 36.0,
        h: 20.0,
        t1: 12.0,
        t2: 8.4,
    },
    Bracket {
        lo: 150.0,
        hi: 170.0,
        b: 40.0,
        h: 22.0,
        t1: 13.0,
        t2: 9.4,
    },
    Bracket {
        lo: 170.0,
        hi: 200.0,
        b: 45.0,
        h: 25.0,
        t1: 15.0,
        t2: 10.4,
    },
];

struct VerdictLists {
    passed: Vec<String>,
    failed: Vec<String>,
}

fn judge_keystd(name: &str, text: &str) -> Result<VerdictLists, String> {
    let mut store = MemoryStore::new();
    let file = format!("{name}.arcl");
    store.insert(&file, text);
    let project = LoadedProject::load(Path::new(&file), &["std/keystd.arql".to_owned()], &store)
        .map_err(|err| format!("{name}: load failed: {err}"))?;
    let (design, _) = project
        .solve(&file, None, &[], SolveMode::Full)
        .map_err(|err| format!("{name}: solve failed: {err:?}"))?;
    let pack_text =
        bundled("std/keystd.arql").ok_or_else(|| "missing std/keystd.arql".to_owned())?;
    let src = Source::new("std/keystd.arql", pack_text);
    let judged = judge(&design, &src).map_err(|err| format!("{name}: judge failed: {err:?}"))?;
    let passed = judged
        .verdicts
        .iter()
        .filter(|v| v.pass)
        .map(|v| v.rule.clone())
        .collect();
    let failed = judged
        .verdicts
        .iter()
        .filter(|v| !v.pass)
        .map(|v| v.rule.clone())
        .collect();
    Ok(VerdictLists { passed, failed })
}

fn custom_key_design(d: f64, length: f64, b: f64, h: f64, t1: f64, t2: f64) -> String {
    let proud = (h - t1).max(0.0);
    format!(
        "arc 0.1.0\n\npart key_size {{\n  in d: length\n  in width: length\n  in height: length\n  in shaft_depth: length\n  in hub_depth: length\n}}\n\npart key {{\n  in d: length\n  in length: length\n  in width: length\n  in height: length\n  in shaft_depth: length\n  in hub_depth: length\n  in proud: length\n  size = key_size {{ d = d, width = width, height = height, shaft_depth = shaft_depth, hub_depth = hub_depth }}\n}}\n\npart cell {{\n  k = key {{ d = {d} mm, length = {length} mm, width = {b} mm, height = {h} mm, shaft_depth = {t1} mm, hub_depth = {t2} mm, proud = {proud} mm }}\n}}\n"
    )
}

#[test]
fn din6885_all_brackets_pass_on_std_key_and_custom_key() -> Result<(), String> {
    for (idx, row) in BRACKETS.iter().enumerate() {
        let mid = 0.5 * (row.lo + row.hi);
        for d in [row.lo + 0.01, mid, row.hi] {
            let len = (row.b * 2.0).max(6.0);
            let std_src = format!(
                "arc 0.1.0\n\nuse std/key\n\npart cell {{\n  k = key {{ d = {d} mm, length = {len} mm }}\n}}\n"
            );
            let got = judge_keystd(&format!("std_{idx}"), &std_src)?;
            if !got.failed.is_empty() {
                return Err(format!(
                    "bracket {idx} d={d} std/key failed: {:?}",
                    got.failed
                ));
            }
            for rule in ["din6885_key_size_section", "din6885_key_part_section"] {
                if !got.passed.iter().any(|r| r == rule) {
                    return Err(format!(
                        "bracket {idx} d={d} did not fire {rule}: {:?}",
                        got.passed
                    ));
                }
            }
            let valid_src = custom_key_design(d, len, row.b, row.h, row.t1, row.t2);
            let got = judge_keystd(&format!("ok_{idx}"), &valid_src)?;
            if !got.failed.is_empty() {
                return Err(format!(
                    "bracket {idx} d={d} valid custom failed: {:?}",
                    got.failed
                ));
            }
            for rule in ["din6885_key_size_section", "din6885_key_part_section"] {
                if !got.passed.iter().any(|r| r == rule) {
                    return Err(format!(
                        "bracket {idx} d={d} custom did not fire {rule}: {:?}",
                        got.passed
                    ));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn din6885_all_brackets_catch_adjacent_mismatches_and_70_vs_105_case() -> Result<(), String> {
    for (idx, row) in BRACKETS.iter().enumerate() {
        let wrong = if idx + 1 < BRACKETS.len() {
            &BRACKETS[idx + 1]
        } else {
            &BRACKETS[idx - 1]
        };
        let d = 0.5 * (row.lo + row.hi);
        let len = (wrong.b * 2.0).max(6.0);
        let bad_src = custom_key_design(d, len, wrong.b, wrong.h, row.t1, row.t2);
        let got = judge_keystd(&format!("bad_{idx}"), &bad_src)?;
        for rule in ["din6885_key_size_section", "din6885_key_part_section"] {
            if !got.failed.iter().any(|r| r == rule) {
                return Err(format!(
                    "bracket {idx} d={d} wrong {}x{} missed {rule}: failed={:?}",
                    wrong.b, wrong.h, got.failed
                ));
            }
        }
    }
    let got_70_bad = judge_keystd(
        "d70_28x16",
        &custom_key_design(70.0, 68.0, 28.0, 16.0, 10.0, 6.4),
    )?;
    if !got_70_bad
        .failed
        .iter()
        .any(|r| r == "din6885_key_size_section")
        || !got_70_bad
            .failed
            .iter()
            .any(|r| r == "din6885_key_part_section")
    {
        return Err(format!(
            "d=70 with 28x16 must fail both rules: {:?}",
            got_70_bad.failed
        ));
    }
    let got_70_ok = judge_keystd(
        "d70_20x12",
        &custom_key_design(70.0, 68.0, 20.0, 12.0, 7.5, 4.9),
    )?;
    if !got_70_ok.failed.is_empty() {
        return Err(format!("d=70 with 20x12 must pass: {:?}", got_70_ok.failed));
    }
    let got_105_ok = judge_keystd(
        "d105_28x16",
        &custom_key_design(105.0, 68.0, 28.0, 16.0, 10.0, 6.4),
    )?;
    if !got_105_ok.failed.is_empty() {
        return Err(format!(
            "d=105 with 28x16 must pass: {:?}",
            got_105_ok.failed
        ));
    }
    let got_short = judge_keystd(
        "short_key",
        &custom_key_design(70.0, 10.0, 20.0, 12.0, 7.5, 4.9),
    )?;
    if !got_short
        .failed
        .iter()
        .any(|r| r == "din6885_key_part_section")
    {
        return Err(format!(
            "key length < width must fail din6885_key_part_section: {:?}",
            got_short.failed
        ));
    }
    Ok(())
}

#[test]
fn given_by_accepts_file_upload_drawing_document_aliases() -> Result<(), String> {
    let cases = [
        ("file: input.pdf, page 2", "input.pdf, page 2"),
        ("upload: spec.pdf", "spec.pdf"),
        ("drawing: HGTC-17-07, sheet 1", "HGTC-17-07, sheet 1"),
        ("document: TCVN 2261", "TCVN 2261"),
        ("source: ISO 1101", "ISO 1101"),
    ];
    for (raw, want) in cases {
        let parsed = NeedOrigin::parse(raw).map_err(|err| format!("{raw}: {err}"))?;
        if parsed != NeedOrigin::Source(want.to_owned()) {
            return Err(format!("{raw}: expected Source({want:?}), got {parsed:?}"));
        }
    }
    for bad in ["file:", "upload:  ", "drawing", "rumor"] {
        let err = NeedOrigin::parse(bad)
            .err()
            .ok_or_else(|| format!("{bad} should fail"))?;
        if !err.contains("file: input.pdf, page 2") {
            return Err(format!("{bad}: expected worked example in `{err}`"));
        }
    }
    Ok(())
}

#[test]
fn single_file_verify_skips_unrelated_spec_needs_while_folder_verify_fails() -> Result<(), String> {
    let dir = TempDir::new().map_err(|err| format!("tempdir: {err}"))?;
    let design_dir = dir.path().join("design");
    fs::create_dir_all(&design_dir).map_err(|err| format!("mkdir: {err}"))?;
    fs::write(
        design_dir.join("Arc.toml"),
        "[project]\nname = \"multi\"\nentry = \"reducer.arcl\"\nspec = \"spec.arql\"\n",
    )
    .map_err(|err| format!("write Arc.toml: {err}"))?;
    fs::write(
        design_dir.join("reducer.arcl"),
        "arc 0.1.0\n\npart reducer {\n  in span = 120 mm\n  body = block { length = span, width = 80 mm, height = 60 mm }\n  check span >= 100 mm\n}\n",
    )
    .map_err(|err| format!("write reducer.arcl: {err}"))?;
    fs::write(
        design_dir.join("drive.arcl"),
        "arc 0.1.0\n\npart drive {\n  in power_kw = 5 kW\n  body = cylinder { d = 40 mm, length = 80 mm }\n  check power_kw > 0 kW\n}\n",
    )
    .map_err(|err| format!("write drive.arcl: {err}"))?;
    fs::write(
        design_dir.join("spec.arql"),
        "arc 0.1.0\n\nrule reducer_span_ok {\n  for r in reducer\n  check r.span >= 100 mm\n}\n\nrule drive_power_ok {\n  for d in drive\n  check d.power_kw >= 4 kW\n}\n\nneed N1 {\n  must = \"reducer spans at least 100 mm\"\n  given_by = \"file: input.pdf, page 2\"\n  verified_by = \"rule\"\n  rule = \"reducer_span_ok\"\n}\n\nneed N2 {\n  must = \"drive delivers at least 4 kW\"\n  given_by = \"drawing: D-01\"\n  verified_by = \"rule\"\n  rule = \"drive_power_ok\"\n}\n",
    )
    .map_err(|err| format!("write spec.arql: {err}"))?;

    let reducer_path = design_dir.join("reducer.arcl");
    let single = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["verify", reducer_path.to_str().unwrap_or("")])
        .output()
        .map_err(|err| format!("spawn single verify: {err}"))?;
    let single_out = String::from_utf8_lossy(&single.stdout);
    let single_err = String::from_utf8_lossy(&single.stderr);
    if !single.status.success() {
        return Err(format!(
            "single-file verify should pass:\n{single_out}\n{single_err}"
        ));
    }
    if !single_out.contains("N2") || !single_out.contains("not applicable to this file") {
        return Err(format!(
            "expected N2 skip note in single-file verify:\n{single_out}"
        ));
    }

    let folder = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["verify", design_dir.to_str().unwrap_or("")])
        .output()
        .map_err(|err| format!("spawn folder verify: {err}"))?;
    let folder_out = String::from_utf8_lossy(&folder.stdout);
    if folder.status.code() != Some(1) {
        return Err(format!(
            "folder verify must strictly fail unmatched N2:\n{folder_out}"
        ));
    }
    if !folder_out.contains("matched nothing") {
        return Err(format!(
            "expected matched nothing in folder verify:\n{folder_out}"
        ));
    }

    let record = Record {
        files: [(
            "reducer.arcl".to_owned(),
            fs::read_to_string(&reducer_path).map_err(|err| format!("read: {err}"))?,
        )]
        .into(),
        ..Record::default()
    };
    let design = record
        .design("reducer.arcl", None)
        .map_err(|err| format!("design: {err:?}"))?;
    let spec_src = Source::new(
        "spec.arql",
        fs::read_to_string(design_dir.join("spec.arql")).map_err(|err| format!("read: {err}"))?,
    );
    let single_report = check_needs_scoped(&design, &[&spec_src], SpecScope::SingleFile)
        .map_err(|err| format!("single scoped: {err:?}"))?;
    if !matches!(single_report.needs[0].status, NeedStatus::Satisfied) {
        return Err(format!(
            "N1 should be Satisfied: {:?}",
            single_report.needs[0]
        ));
    }
    if !matches!(single_report.needs[1].status, NeedStatus::Open(_)) {
        return Err(format!(
            "N2 should be Open on single file: {:?}",
            single_report.needs[1]
        ));
    }
    let folder_report = check_needs_scoped(&design, &[&spec_src], SpecScope::Folder)
        .map_err(|err| format!("folder scoped: {err:?}"))?;
    if !matches!(folder_report.needs[1].status, NeedStatus::Failed(_)) {
        return Err(format!(
            "N2 should be Failed on folder: {:?}",
            folder_report.needs[1]
        ));
    }
    Ok(())
}
