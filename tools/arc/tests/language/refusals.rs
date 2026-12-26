use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn arc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_arc")
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn temp_dir(name: &str) -> Result<PathBuf, String> {
    let dir = crate::place::own(module_path!())
        .join("arc_refusals")
        .join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|err| format!("clean {}: {err}", dir.display()))?;
    }
    fs::create_dir_all(&dir).map_err(|err| format!("mkdir {}: {err}", dir.display()))?;
    Ok(dir)
}

fn cleanup(dir: &Path) {
    if let Err(err) = fs::remove_dir_all(dir) {
        eprintln!("cleanup {}: {err}", dir.display());
    }
}

fn run_arc(args: &[&str]) -> Result<(i32, String, String), String> {
    let output = Command::new(arc_bin())
        .args(args)
        .output()
        .map_err(|err| format!("spawn arc {:?}: {err}", args))?;
    let code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if stderr.contains("panicked at") || stdout.contains("panicked at") {
        return Err(format!(
            "arc {:?} panicked:\nstdout:\n{stdout}\nstderr:\n{stderr}",
            args
        ));
    }
    Ok((code, stdout, stderr))
}

fn write_file(dir: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
    let path = dir.join(name);
    fs::write(&path, text).map_err(|err| format!("write {}: {err}", path.display()))?;
    Ok(path)
}

#[test]
fn duplicate_cad_block_reports_file_line_and_fix() -> Result<(), String> {
    let dir = temp_dir("dup_cad")?;
    let file = write_file(
        &dir,
        "dup.arcl",
        "arc 0.1.0\npart p {\n  cad = { views = [\"front\"] }\n  cad = { views = [\"top\"] }\n  b = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\n",
    )?;
    let (code, _, stderr) = run_arc(&["verify", file.to_string_lossy().as_ref()])?;
    cleanup(&dir);
    if code == 0 {
        return Err("expected non-zero exit for duplicate cad block".to_owned());
    }
    if !stderr.contains("dup.arcl:4:")
        || !stderr.contains("`cad` is given twice")
        || !stderr.contains("fix:")
    {
        return Err(format!("unexpected diagnostic:\n{stderr}"));
    }
    Ok(())
}

#[test]
fn unknown_std_module_typo_suggests_shell() -> Result<(), String> {
    let dir = temp_dir("std_typo")?;
    let file = write_file(&dir, "typo.arcl", "arc 0.1.0\nuse std/shel\npart p {}\n")?;
    let (code, _, stderr) = run_arc(&["verify", file.to_string_lossy().as_ref()])?;
    cleanup(&dir);
    if code == 0 {
        return Err("expected non-zero exit for unknown std module".to_owned());
    }
    if !stderr.contains("std/shel") || !stderr.contains("did you mean `use std/shell`") {
        return Err(format!("unexpected diagnostic:\n{stderr}"));
    }
    Ok(())
}

#[test]
fn unknown_cylinder_input_lists_valid_inputs() -> Result<(), String> {
    let dir = temp_dir("bad_input")?;
    let file = write_file(
        &dir,
        "cyl.arcl",
        "arc 0.1.0\npart p {\n  b = cylinder { bore = 20 mm, d = 40 mm, length = 30 mm }\n}\n",
    )?;
    let (code, _, stderr) = run_arc(&["verify", file.to_string_lossy().as_ref()])?;
    cleanup(&dir);
    if code == 0 {
        return Err("expected non-zero exit for unknown cylinder input".to_owned());
    }
    if !stderr.contains("takes no `bore`") || !stderr.contains("fix: it takes d, length") {
        return Err(format!("unexpected diagnostic:\n{stderr}"));
    }
    Ok(())
}

#[test]
fn missing_pick_row_suggests_closest_match() -> Result<(), String> {
    let dir = temp_dir("pick_row")?;
    let file = write_file(
        &dir,
        "row.arcl",
        "arc 0.1.0\npart p {\n  let rows = [{ name = \"6205\", d = 25 mm }, { name = \"6206\", d = 30 mm }]\n  picked = pick(rows, \"name\", \"6205x\")\n}\n",
    )?;
    let (code, _, stderr) = run_arc(&["verify", file.to_string_lossy().as_ref()])?;
    cleanup(&dir);
    if code == 0 {
        return Err("expected non-zero exit for missing pick row".to_owned());
    }
    if !stderr.contains("no row has `name`") || !stderr.contains("did you mean `6205`") {
        return Err(format!("unexpected diagnostic:\n{stderr}"));
    }
    Ok(())
}

#[test]
fn render_parts_rejects_file_extension_output() -> Result<(), String> {
    let dir = temp_dir("parts_out")?;
    let sample = repo_root().join("tools/arc/tests/parts/gearbox.arcl");
    let bad_out = dir.join("out.dxf");
    let (code, _, stderr) = run_arc(&[
        "render",
        sample.to_string_lossy().as_ref(),
        "--parts",
        "-o",
        bad_out.to_string_lossy().as_ref(),
    ])?;
    cleanup(&dir);
    if code == 0 {
        return Err("expected non-zero exit for --parts -o out.dxf".to_owned());
    }
    if !stderr.contains("looks like a file path, not a folder") || !stderr.contains("fix:") {
        return Err(format!("unexpected diagnostic:\n{stderr}"));
    }
    Ok(())
}

#[test]
fn init_unknown_kind_exits_two_with_guidance() -> Result<(), String> {
    let (code_bad, _, err_bad) = run_arc(&["init", "--kind", "nonexistent_thing"])?;
    if code_bad != 2 || !err_bad.contains("valid kinds:") {
        return Err(format!(
            "nonexistent_thing returned code={code_bad}:\n{err_bad}"
        ));
    }
    let (code_near, _, err_near) = run_arc(&["init", "--kind", "braket"])?;
    if code_near != 2 || !err_near.contains("did you mean `bracket`") {
        return Err(format!("braket returned code={code_near}:\n{err_near}"));
    }
    Ok(())
}

#[test]
fn opaque_enclosed_assembly_warns_to_add_section_or_open() -> Result<(), String> {
    let dir = temp_dir("opaque_asm")?;
    let file = write_file(
        &dir,
        "enc.arcl",
        "arc 0.1.0\npart housing {\n  body = block { length = 200 mm, width = 200 mm, height = 200 mm }\n  cavity = block { length = 160 mm, width = 160 mm, height = 160 mm, cut = true }\n  join cavity in body.top { at = 100 mm, across = 100 mm }\n}\npart core {\n  body = block { length = 20 mm, width = 20 mm, height = 20 mm }\n}\npart asm {\n  cad = { views = [\"front\", \"left\"] }\n  h = housing {}\n  c1 = core {}\n  c2 = core {}\n  c3 = core {}\n  c4 = core {}\n  c5 = core {}\n  join c1 on h.body.bottom { at = 40 mm, across = 40 mm, lift = -40 mm }\n  join c2 on h.body.bottom { at = 100 mm, across = 40 mm, lift = -40 mm }\n  join c3 on h.body.bottom { at = 160 mm, across = 40 mm, lift = -40 mm }\n  join c4 on h.body.bottom { at = 40 mm, across = 100 mm, lift = -40 mm }\n  join c5 on h.body.bottom { at = 100 mm, across = 100 mm, lift = -40 mm }\n}\n",
    )?;
    let (code, stdout, stderr) = run_arc(&["verify", file.to_string_lossy().as_ref()])?;
    cleanup(&dir);
    let combined = format!("{stdout}\n{stderr}");
    if code == 0 {
        return Err(format!(
            "expected finding exit for enclosed clash fixture:\n{combined}"
        ));
    }
    if !combined.contains("opaque assembly elevation hides internal components")
        || !combined.contains("cad.open")
    {
        return Err(format!("missing opaque assembly diagnostic:\n{combined}"));
    }
    Ok(())
}

#[test]
fn large_solid_disc_triggers_dfm_cast_19() -> Result<(), String> {
    let dir = temp_dir("solid_disc")?;
    let file = write_file(
        &dir,
        "disc.arcl",
        "arc 0.1.0\npart disc_blank {\n  in d = 240 mm\n  in width = 60 mm\n  in solid = false\n  in webbed = false\n  body = cylinder { d = d, length = width }\n}\n",
    )?;
    let rules = repo_root().join("std/rules/dfm_cast.arql");
    let (code, stdout, stderr) = run_arc(&[
        "verify",
        file.to_string_lossy().as_ref(),
        rules.to_string_lossy().as_ref(),
    ])?;
    cleanup(&dir);
    let combined = format!("{stdout}\n{stderr}");
    if code != 1 || !combined.contains("DFM-CAST-19") {
        return Err(format!(
            "expected exit 1 + DFM-CAST-19, got {code}:\n{combined}"
        ));
    }
    Ok(())
}

#[test]
fn cascade_suppression_hides_downstream_until_full() -> Result<(), String> {
    let dir = temp_dir("cascade")?;
    write_file(
        &dir,
        "broken.arcl",
        "arc 0.1.0\n\npart broken {\n  x = \n}\n",
    )?;
    write_file(
        &dir,
        "demo.arcl",
        "arc 0.1.0\n\npart demo {\n  in wall = 2 mm\n  body = block { length = 20 mm, width = 20 mm, height = 20 mm }\n  check wall >= 10 mm, \"wall too thin\"\n  check wall >= 20 mm, \"wall far too thin\"\n}\n",
    )?;
    let (code, stdout, stderr) = run_arc(&["verify", dir.to_string_lossy().as_ref()])?;
    if code != 1
        || !stdout.contains("broken.arcl:")
        || !stdout.contains("downstream cascade errors suppressed")
        || stdout.contains("wall too thin")
    {
        cleanup(&dir);
        return Err(format!(
            "unexpected suppressed output (code={code}):\n{stdout}\n{stderr}"
        ));
    }
    let (full_code, full_out, full_err) =
        run_arc(&["verify", dir.to_string_lossy().as_ref(), "--full"])?;
    cleanup(&dir);
    if full_code != 1
        || full_out.contains("downstream cascade errors suppressed")
        || !full_out.contains("wall too thin")
        || !full_out.contains("wall far too thin")
    {
        return Err(format!(
            "unexpected --full output (code={full_code}):\n{full_out}\n{full_err}"
        ));
    }
    Ok(())
}

#[test]
fn solve_infeasible_range_reports_near_miss_and_failing_check() -> Result<(), String> {
    let dir = temp_dir("solve_infeasible")?;
    let file = write_file(
        &dir,
        "impossible.arcl",
        "arc 0.1.0\npart impossible {\n  in wall = 5 mm\n  material = \"S235\"\n  body = block { length = 60 mm, width = 40 mm, height = wall }\n  check wall >= 12 mm, \"needs thicker wall\"\n  check wall <= 10 mm, \"upper limit\"\n}\n",
    )?;
    let (code, stdout, stderr) = run_arc(&[
        "verify",
        file.to_string_lossy().as_ref(),
        "--solve",
        "wall=4mm..16mm:2mm",
        "--json",
    ])?;
    cleanup(&dir);
    if code != 1 {
        return Err(format!("expected exit 1, got {code}:\n{stdout}\n{stderr}"));
    }
    let report: Value = serde_json::from_str(&stdout)
        .map_err(|err| format!("parse solve json: {err}\n{stdout}"))?;
    let failed = report["near_miss"]["failed_checks"]
        .as_array()
        .ok_or_else(|| format!("missing near_miss.failed_checks:\n{stdout}"))?;
    if report["pass"] != false || failed.is_empty() {
        return Err(format!("unexpected solve report:\n{stdout}"));
    }
    Ok(())
}

#[test]
fn empty_load_cycle_reports_clear_check_failure() -> Result<(), String> {
    let dir = temp_dir("empty_cycle")?;
    let file = write_file(
        &dir,
        "cycle.arcl",
        "arc 0.1.0\nuse std/drive\npart p {\n  c = load_cycle { steps = [] }\n}\n",
    )?;
    let (code, stdout, stderr) = run_arc(&["verify", file.to_string_lossy().as_ref()])?;
    cleanup(&dir);
    let combined = format!("{stdout}\n{stderr}");
    if code == 0 || !combined.contains("give at least one step in steps") {
        return Err(format!(
            "expected empty cycle check failure, got {code}:\n{combined}"
        ));
    }
    if combined.contains("no row has `n` for 1") {
        return Err(format!("opaque pick failure leaked:\n{combined}"));
    }
    Ok(())
}

#[test]
fn dims_false_on_assembly_emits_hushed_note() -> Result<(), String> {
    let dir = temp_dir("dims_false_asm")?;
    let file = write_file(
        &dir,
        "asm.arcl",
        "arc 0.1.0\n\npart block_piece {\n  body = block { length = 40 mm, width = 30 mm, height = 20 mm }\n}\n\npart asm {\n  cad = { views = [\"front\"], dims = false }\n  one = block_piece {}\n}\n",
    )?;
    let (code, stdout, stderr) = run_arc(&["verify", file.to_string_lossy().as_ref()])?;
    cleanup(&dir);
    let combined = format!("{stdout}\n{stderr}");
    if code != 0 {
        return Err(format!("expected note (exit 0), got {code}:\n{combined}"));
    }
    if !combined.contains("dims = false suppresses all drawing dimensions")
        || !combined.contains("dims = [{ hide = \"across\" }]")
    {
        return Err(format!("missing assembly dims=false note:\n{combined}"));
    }
    Ok(())
}

#[test]
fn read_rejects_non_arc_extensions_with_native_read_hint() -> Result<(), String> {
    let dir = temp_dir("non_arc_read")?;
    for name in ["plan.json", "run.log", "notes.md", "cfg.toml", "script.py"] {
        let file = write_file(&dir, name, "{ \"step\": 1 }\n")?;
        let path = file.to_string_lossy().into_owned();
        for args in [
            vec!["read", path.as_str()],
            vec!["read", path.as_str(), "--json"],
        ] {
            let (code, stdout, stderr) = run_arc(&args)?;
            let combined = format!("{stdout}\n{stderr}");
            if code != 2
                || !combined.contains("is not an Arc file (.arcl/.arql/.dxf/.dwg)")
                || !combined.contains("native `read` tool")
                || combined.contains("make the first line arc 0.1.0")
            {
                cleanup(&dir);
                return Err(format!(
                    "unexpected response for {args:?} (code={code}):\n{combined}"
                ));
            }
        }
    }
    cleanup(&dir);
    Ok(())
}

#[test]
fn read_source_match_miss_lists_available_parts_and_tables() -> Result<(), String> {
    let (code, stdout, stderr) = run_arc(&[
        "read",
        "std/key.arcl",
        "--source",
        "--match",
        "nope_missing_symbol",
    ])?;
    let combined = format!("{stdout}\n{stderr}");
    if code != 2
        || !combined.contains("no line matched")
        || !combined.contains("available parts/tables:")
        || !combined.contains("key_size")
    {
        return Err(format!(
            "unexpected match miss response (code={code}):\n{combined}"
        ));
    }
    Ok(())
}

#[test]
fn advice_suggests_solve_when_no_way_out_found() -> Result<(), String> {
    let dir = temp_dir("solve_hint")?;
    let file = write_file(
        &dir,
        "unreachable.arcl",
        "arc 0.1.0\n\npart demo {\n  in x = 1 mm\n  body = block { length = 20 mm, width = 20 mm, height = 10 mm }\n  check x >= 1000 mm, \"far away\"\n}\n",
    )?;
    let (code, stdout, stderr) = run_arc(&["verify", file.to_string_lossy().as_ref()])?;
    cleanup(&dir);
    let combined = format!("{stdout}\n{stderr}");
    if code != 1
        || !combined.contains("no way out found")
        || !combined.contains("--solve \"x=<lo>..<hi>\"")
    {
        return Err(format!(
            "expected --solve hint on no way out found (code={code}):\n{combined}"
        ));
    }
    Ok(())
}

fn refused(name: &str, body: &str, words: &[&str]) -> Result<(), String> {
    let dir = temp_dir(name)?;
    let text = format!(
        "arc 0.1.0\n\nuse std/hole\n\npart sums {{\n  let d = 10 mm\n}}\n\npart p {{\n  base = block {{ length = 90 mm, width = 60 mm, height = 8 mm }}\n{body}\n}}\n"
    );
    let file = write_file(&dir, "p.arcl", &text)?;
    let (code, stdout, stderr) = run_arc(&["verify", file.to_string_lossy().as_ref()])?;
    cleanup(&dir);
    let told = format!("{stdout}{stderr}");
    let lost = words.iter().find(|word| !told.contains(**word));
    match lost {
        _ if code == 0 => Err(format!("{name} passed:\n{told}")),
        Some(word) => Err(format!("{name} never says `{word}`:\n{told}")),
        None => Ok(()),
    }
}

#[test]
fn a_part_read_as_a_value_says_how_to_make_one() -> Result<(), String> {
    refused(
        "part_as_value",
        "  let d = sums.d",
        &["`p` has no `sums`", "my_sums = sums { }"],
    )
}

#[test]
fn a_part_read_where_it_is_made_says_to_name_it() -> Result<(), String> {
    refused(
        "part_unnamed",
        "  check sums { }.d > 3 mm, \"thin\"",
        &["does not belong here", "then read `one.NAME`"],
    )
}

#[test]
fn every_solid_without_a_join_is_named_at_once() -> Result<(), String> {
    let block = "block { length = 9 mm, width = 9 mm, height = 9 mm }";
    refused(
        "no_joins",
        &format!("  one = {block}\n  two = {block}\n  three = {block}"),
        &["add `join one on base`", "`two`, `three`"],
    )
}

#[test]
fn a_solid_eaten_by_a_hole_names_the_hole() -> Result<(), String> {
    refused(
        "eaten",
        "  pin = cylinder { d = 10 mm, length = 20 mm, view = \"top\" }\n  join pin on base.top { left = 25 mm, centred = true }\n  arm = block { length = 60 mm, width = 24 mm, height = 8 mm }\n  join arm on base.top { left = 25 mm, centred = true }\n  bore = hole { d = 10.2 mm, depth = 8 mm }\n  join bore in arm.top { left = 0 mm, centred = true }",
        &["because `bore` cuts the rest away", "a part of their own"],
    )
}

#[test]
fn fast_only_fail_passes_clean_and_prints_failures_only() -> Result<(), String> {
    let dir = temp_dir("fast_only_fail")?;
    let good = write_file(
        &dir,
        "good.arcl",
        "arc 0.1.0\n\npart ok {\n  in wall = 10 mm\n  body = block { length = 40 mm, width = 20 mm, height = wall }\n  check wall >= 6 mm, \"min wall\"\n}\n",
    )?;
    let bad = write_file(
        &dir,
        "bad.arcl",
        "arc 0.1.0\n\npart bad {\n  in wall = 2 mm\n  body = block { length = 40 mm, width = 20 mm, height = wall }\n  check wall >= 6 mm, \"min wall\"\n}\n",
    )?;
    let (ok_code, ok_out, ok_err) = run_arc(&[
        "verify",
        good.to_string_lossy().as_ref(),
        "--fast",
        "--only",
        "fail",
    ])?;
    let (bad_code, bad_out, bad_err) = run_arc(&[
        "verify",
        bad.to_string_lossy().as_ref(),
        "--fast",
        "--only",
        "fail",
    ])?;
    cleanup(&dir);
    if ok_code != 0 || !ok_out.contains("pass (fast):") || ok_out.contains("headroom") {
        return Err(format!(
            "clean --fast --only fail failed (code={ok_code}):\n{ok_out}\n{ok_err}"
        ));
    }
    if bad_code != 1
        || !bad_out.contains("min wall")
        || !bad_out.contains("fail (fast):")
        || bad_out.contains("headroom")
    {
        return Err(format!(
            "broken --fast --only fail failed (code={bad_code}):\n{bad_out}\n{bad_err}"
        ));
    }
    Ok(())
}
