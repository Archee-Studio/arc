mod emit_common;
use emit_common as common;

use arc_compiler::air::{Digest, Dims, verify_file_digest};
use arc_compiler::emit::{
    Artifact, ArtifactSet, EmitError, EmitInput, EmitRegistry, SolvedParam, ViewKind, WatExpr,
    WatFunction, aggregate_bom,
};
use arc_sys::fs::{Fs, MemFs};

use common::{TestResult, build_fixture, check};

fn has_balanced_parens(text: &str) -> bool {
    let mut depth: i64 = 0;
    let mut in_string = false;
    let mut escaped = false;
    for ch in text.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    !in_string && depth == 0
}

#[test]
fn emits_deterministic_bit_identical_artifacts_to_memfs() -> TestResult {
    let fix_a = build_fixture(false)?;
    let fix_b = build_fixture(true)?;
    let registry = EmitRegistry::with_builtins();
    let views = [ViewKind::Wasm, ViewKind::Doc, ViewKind::Bom, ViewKind::Ir];

    let input_a = EmitInput {
        design_name: "lox_turbopump_assembly",
        packages: &fix_a.packages,
        linked: &fix_a.linked,
        solved_params: &fix_a.solved_params,
        wat_functions: &fix_a.wat_functions,
    };
    let input_b = EmitInput {
        design_name: "lox_turbopump_assembly",
        packages: &fix_b.packages,
        linked: &fix_b.linked,
        solved_params: &fix_b.solved_params,
        wat_functions: &fix_b.wat_functions,
    };

    let mut fs_a = MemFs::new();
    let mut fs_b = MemFs::new();
    let set_a = registry.emit_to_fs(&views, &input_a, &mut fs_a, "out/build")?;
    let set_b = registry.emit_to_fs(
        &[ViewKind::Ir, ViewKind::Bom, ViewKind::Doc, ViewKind::Wasm],
        &input_b,
        &mut fs_b,
        "out/build",
    )?;

    check(
        set_a.manifest_digest == set_b.manifest_digest,
        "manifest_digest must be bit-identical across runs and input order",
    )?;
    check(
        set_a.artifacts.len() == 6,
        "expected 6 artifacts (air, summary, csv, json, md, wat)",
    )?;
    check(
        fs_a.file_count() == 6,
        "expected 6 files written atomically to MemFs",
    )?;

    let expected_paths = [
        "bom/bom.csv",
        "bom/bom.json",
        "doc/dossier.md",
        "ir/design.air",
        "ir/ir.summary.json",
        "wasm/design.wat",
    ];
    for (artifact, expected) in set_a.artifacts.iter().zip(expected_paths.iter()) {
        check(
            artifact.rel_path == *expected,
            "artifacts must be deterministically sorted by rel_path",
        )?;
        let stored = fs_a.read(&format!("out/build/{}", artifact.rel_path))?;
        check(stored == artifact.bytes, "MemFs contents diverged")?;
        check(
            Digest::from_hash(blake3::hash(&stored)) == artifact.digest,
            "artifact BLAKE3 digest mismatch",
        )?;
    }

    let air_bytes = fs_a.read("out/build/ir/design.air")?;
    let header = verify_file_digest(&air_bytes)?;
    check(
        (header.format_major, header.format_minor, header.format_patch) == (0, 1, 0),
        "expected .air format 0.1.0",
    )?;

    let summary_text = String::from_utf8(fs_a.read("out/build/ir/ir.summary.json")?)?;
    check(
        summary_text.contains("\"schema\": \"arc.ir.summary.0.1.0\""),
        "missing IR summary schema 0.1.0",
    )?;
    check(
        summary_text.contains(&fix_a.linked.world_digest.to_string()),
        "IR summary missing world_digest",
    )?;

    Ok(())
}

#[test]
fn bom_folds_48_bolts_and_64_caps_accurately() -> TestResult {
    let fix = build_fixture(false)?;
    let lines = aggregate_bom(&fix.linked.folded_bodies);
    check(lines.len() == 4, "expected 4 folded BOM lines")?;

    let bolt_line = lines
        .iter()
        .find(|line| line.representative_name == "flange_bolt_00")
        .ok_or("missing flange_bolt_00 BOM line")?;
    check(bolt_line.qty == 48, "expected 48 flange bolts folded to 1 line")?;
    check(
        bolt_line.packages == vec!["turbopump".to_owned()],
        "unexpected bolt package list",
    )?;

    let cap_line = lines
        .iter()
        .find(|line| line.representative_name == "c_decouple_00")
        .ok_or("missing c_decouple_00 BOM line")?;
    check(cap_line.qty == 64, "expected 64 decoupling caps folded to 1 line")?;

    let registry = EmitRegistry::with_builtins();
    let input = EmitInput {
        design_name: "lox_turbopump_assembly",
        packages: &fix.packages,
        linked: &fix.linked,
        solved_params: &fix.solved_params,
        wat_functions: &fix.wat_functions,
    };
    let mut fs = MemFs::new();
    let _set = registry.emit_to_fs(&[ViewKind::Bom], &input, &mut fs, "")?;

    let csv = String::from_utf8(fs.read("bom/bom.csv")?)?;
    check(
        csv.starts_with("body_digest,representative_name,qty,packages\n"),
        "unexpected CSV header",
    )?;
    check(
        csv.contains(",flange_bolt_00,48,turbopump\n"),
        "CSV missing folded 48 flange bolts",
    )?;
    check(
        csv.contains(",c_decouple_00,64,flight_controller_pcb\n"),
        "CSV missing folded 64 decoupling caps",
    )?;

    let json = String::from_utf8(fs.read("bom/bom.json")?)?;
    check(
        json.contains("\"total_instances\": 114"),
        "JSON missing total_instances 114",
    )?;
    check(
        json.contains("\"folded_duplicates\": 110"),
        "JSON missing folded_duplicates 110",
    )?;
    Ok(())
}

#[test]
fn dossier_and_wat_contain_complete_engineering_outputs() -> TestResult {
    let fix = build_fixture(false)?;
    let registry = EmitRegistry::with_builtins();
    let input = EmitInput {
        design_name: "lox_turbopump_assembly",
        packages: &fix.packages,
        linked: &fix.linked,
        solved_params: &fix.solved_params,
        wat_functions: &fix.wat_functions,
    };
    let mut fs = MemFs::new();
    let _set = registry.emit_to_fs(&[ViewKind::Doc, ViewKind::Wasm], &input, &mut fs, "dist")?;

    let md = String::from_utf8(fs.read("dist/doc/dossier.md")?)?;
    for expected in [
        "lox_turbopump_assembly",
        "turbopump",
        "cryo_injector",
        "flight_controller_pcb",
        "env.CryoLOX",
        "shop.SlmInconel718",
        "shop.Pcb6LayerIpcClass3",
        "Folded Duplicates Saved: `110`",
        "turbopump.discharge_pressure_pa",
        "28000000.0",
    ] {
        check(md.contains(expected), &format!("dossier missing {expected}"))?;
    }
    check(
        md.contains(&fix.linked.world_digest.to_string()),
        "dossier missing world_digest",
    )?;

    let wat = String::from_utf8(fs.read("dist/wasm/design.wat")?)?;
    check(wat.starts_with("(module\n"), "WAT must begin with (module")?;
    check(has_balanced_parens(&wat), "WAT s-expressions are unbalanced")?;
    check(
        wat.contains("(export \"param.turbopump_discharge_pressure_pa\")"),
        "WAT missing discharge_pressure_pa export",
    )?;
    check(
        wat.contains("(export \"param.cryo_injector_throat_offset_m\") (result f64)\n    (f64.const 0.0)"),
        "WAT must normalize -0.0 to 0.0",
    )?;
    check(
        wat.contains("(export \"fn.turbopump_burst_margin\") (param $p0 f64) (param $p1 f64) (result f64)"),
        "WAT missing burst margin function signature",
    )?;
    check(
        wat.contains("(f64.sqrt") && wat.contains("(f64.div"),
        "WAT missing expected f64 instructions",
    )?;
    Ok(())
}

#[test]
fn rejects_unregistered_views_bad_paths_and_invalid_wat_inputs() -> TestResult {
    let fix = build_fixture(false)?;
    let registry = EmitRegistry::with_builtins();
    let input = EmitInput {
        design_name: "lox_turbopump_assembly",
        packages: &fix.packages,
        linked: &fix.linked,
        solved_params: &fix.solved_params,
        wat_functions: &fix.wat_functions,
    };

    let unknown = registry.emit_views(&[ViewKind::Cam], &input);
    check(
        matches!(unknown, Err(EmitError::UnknownView(ViewKind::Cam))),
        "expected UnknownView(Cam)",
    )?;

    check(
        matches!(
            Artifact::new("../escape.air", vec![1]),
            Err(EmitError::UnsafeArtifactPath(_))
        ),
        "expected UnsafeArtifactPath for traversal",
    )?;
    check(
        matches!(
            Artifact::new("/abs/design.air", vec![1]),
            Err(EmitError::UnsafeArtifactPath(_))
        ),
        "expected UnsafeArtifactPath for leading slash",
    )?;

    let dup_a = Artifact::new("bom/bom.csv", vec![1])?;
    let dup_b = Artifact::new("bom/bom.csv", vec![2])?;
    check(
        matches!(
            ArtifactSet::from_artifacts(vec![dup_a, dup_b]),
            Err(EmitError::DuplicateArtifactPath(_))
        ),
        "expected DuplicateArtifactPath",
    )?;

    let bad_params = vec![
        SolvedParam {
            name: "pump-rpm".to_owned(),
            value: 28_000.0,
            unit: "rpm".to_owned(),
            dims: Dims::DIMENSIONLESS,
        },
        SolvedParam {
            name: "pump_rpm".to_owned(),
            value: 29_000.0,
            unit: "rpm".to_owned(),
            dims: Dims::DIMENSIONLESS,
        },
    ];
    let bad_param_input = EmitInput {
        design_name: "lox_turbopump_assembly",
        packages: &fix.packages,
        linked: &fix.linked,
        solved_params: &bad_params,
        wat_functions: &[],
    };
    check(
        matches!(
            registry.emit_views(&[ViewKind::Wasm], &bad_param_input),
            Err(EmitError::DuplicateWatName(_))
        ),
        "expected DuplicateWatName on sanitized identifier collision",
    )?;

    let nan_params = vec![SolvedParam {
        name: "pump.cavitation_index".to_owned(),
        value: f64::NAN,
        unit: "1".to_owned(),
        dims: Dims::DIMENSIONLESS,
    }];
    let nan_input = EmitInput {
        design_name: "lox_turbopump_assembly",
        packages: &fix.packages,
        linked: &fix.linked,
        solved_params: &nan_params,
        wat_functions: &[],
    };
    check(
        matches!(
            registry.emit_views(&[ViewKind::Wasm], &nan_input),
            Err(EmitError::NonFiniteWatValue(_))
        ),
        "expected NonFiniteWatValue on NaN",
    )?;

    let oob_fns = vec![WatFunction {
        name: "turbopump.bad_expr".to_owned(),
        params: vec!["omega_rad_s".to_owned()],
        body: WatExpr::Param(2),
    }];
    let oob_input = EmitInput {
        design_name: "lox_turbopump_assembly",
        packages: &fix.packages,
        linked: &fix.linked,
        solved_params: &[],
        wat_functions: &oob_fns,
    };
    check(
        matches!(
            registry.emit_views(&[ViewKind::Wasm], &oob_input),
            Err(EmitError::WatParamOutOfRange { .. })
        ),
        "expected WatParamOutOfRange",
    )?;

    Ok(())
}
