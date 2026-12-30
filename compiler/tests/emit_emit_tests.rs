mod emit_common;
use emit_common as common;

use arc_compiler::air::{Dims, verify_file_digest};
use arc_compiler::emit::{BomLine, Compiled, FORMATS, SolvedParam, WatExpr, WatFunction};
use arc_sys::format::{Made, Shelf, Wish, Work, pick};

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

fn bolts() -> Vec<BomLine> {
    let line = |number, name: &str, qty, material: &str| BomLine {
        number,
        name: name.to_owned(),
        qty,
        material: material.to_owned(),
        bodies: vec![format!("Pump.{number}")],
    };
    vec![line(1, "Bearing housing, left", 1, "G25"), line(2, "Hex bolt M8x30", 48, "8.8")]
}

fn design(shuffled: bool) -> Result<Compiled, Box<dyn std::error::Error>> {
    let fix = build_fixture(shuffled)?;
    Ok(Compiled {
        design_name: "lox_turbopump_assembly".to_owned(),
        packages: fix.packages,
        linked: fix.linked,
        parts: bolts(),
        missing: None,
        solved_params: fix.solved_params,
        wat_functions: fix.wat_functions,
    })
}

fn run(name: &str, input: Compiled) -> Result<Made, Box<dyn std::error::Error>> {
    let shelf = Shelf::default();
    let _held = shelf.put(input);
    let (row, setting) = pick(&FORMATS, name).ok_or("no such format")?;
    let work = Work { name: "pump", setting, wish: &Wish::default(), shelf: &shelf };
    Ok(row.write.ok_or("no writer")?(&work)?)
}

fn text(made: &Made, index: usize) -> String {
    let bytes = made.files.get(index).map(|file| file.bytes.clone());
    String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned()
}

#[test]
fn every_format_gives_the_same_bytes_for_the_same_design() -> TestResult {
    for row in FORMATS {
        let (first, second) = (run(row.name, design(false)?)?, run(row.name, design(true)?)?);
        check(!first.files.is_empty() && first == second, row.name)?;
    }
    let ir = run("ir", design(false)?)?;
    let air = ir.files.first().map(|file| file.bytes.clone()).unwrap_or_default();
    let header = verify_file_digest(&air)?;
    check(
        (header.format_major, header.format_minor, header.format_patch) == (0, 1, 0),
        "expected .air format 0.1.0",
    )?;
    let digest = design(false)?.linked.world_digest.to_string();
    check(text(&ir, 1).contains(&digest), "the summary has no digest")
}

#[test]
fn the_parts_list_writes_the_lines_it_is_given() -> TestResult {
    let made = run("bom", design(false)?)?;
    let csv = text(&made, 0);
    check(
        csv == "number,name,qty,material,bodies\n1,\"Bearing housing, left\",1,G25,Pump.1\n2,Hex bolt M8x30,48,8.8,Pump.2\n",
        &csv,
    )?;
    let json = text(&made, 1);
    check(json.contains("\"total_instances\": 49"), &json)?;
    check(json.contains("\"unique_lines\": 2"), &json)?;
    let unknown = Compiled {
        missing: Some("nothing joins `cap`".to_owned()),
        ..design(false)?
    };
    check(run("bom", unknown).is_err(), "a design that cannot be solved has no parts list")
}

#[test]
fn dossier_and_wat_contain_complete_engineering_outputs() -> TestResult {
    let input = design(false)?;
    let md = text(&run("dossier", input.clone())?, 0);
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
        md.contains(&input.linked.world_digest.to_string()),
        "dossier missing world_digest",
    )?;

    let wat = text(&run("wat", input)?, 0);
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
fn a_bad_size_or_function_is_refused() -> TestResult {
    let size = |name: &str, value| SolvedParam {
        name: name.to_owned(),
        value,
        unit: "rpm".to_owned(),
        dims: Dims::DIMENSIONLESS,
    };
    let good = design(false)?;
    let twice = Compiled {
        solved_params: vec![size("pump-rpm", 28_000.0), size("pump_rpm", 29_000.0)],
        ..good.clone()
    };
    let endless = Compiled {
        solved_params: vec![size("pump.rpm", f64::NAN)],
        ..good.clone()
    };
    let outside = Compiled {
        wat_functions: vec![WatFunction {
            name: "turbopump.bad_expr".to_owned(),
            params: vec!["omega_rad_s".to_owned()],
            body: WatExpr::Param(2),
        }],
        ..good
    };
    for (input, word) in [(twice, "duplicate"), (endless, "non-finite"), (outside, "out-of-range")] {
        let said = run("wat", input).err().map(|err| err.to_string()).unwrap_or_default();
        check(said.contains(word), &said)?;
    }
    Ok(())
}
