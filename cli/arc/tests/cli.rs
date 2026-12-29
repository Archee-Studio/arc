use arc_cli::{EXIT_FAIL, EXIT_OK, EXIT_USAGE, run_cli};
use arc_sys::fs::{Fs, MemFs, NativeFs};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn repo_fs() -> Result<NativeFs, arc_sys::fs::FsError> {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let root = format!("{manifest}/../..");
    NativeFs::new(root)
}

#[test]
fn help_and_version() {
    let mut fs = MemFs::new();
    let h = run_cli(&args(&["--help"]), &mut fs);
    assert_eq!(h.exit_code, EXIT_OK);
    assert!(h.stdout.contains("arc 0.1.0"));
    assert!(h.stdout.contains("check, c"));
    assert!(h.stdout.contains("build, b"));
    assert!(!h.stdout.contains("lsp"));

    let ha = run_cli(&args(&["--help-all"]), &mut fs);
    assert_eq!(ha.exit_code, EXIT_OK);
    assert!(ha.stdout.contains("import"));
    assert!(ha.stdout.contains("cache"));
    assert!(ha.stdout.contains("lsp"));
    assert!(ha.stdout.contains("mcp"));
    assert!(ha.stdout.contains("guide"));
    assert!(!ha.stdout.contains("  read "));

    let v = run_cli(&args(&["-V"]), &mut fs);
    assert_eq!(v.exit_code, EXIT_OK);
    assert_eq!(v.stdout.trim(), "arc 0.1.0");
}

#[test]
fn check_turbopump_human_and_json() {
    let mut mem = MemFs::new();
    let stage = r#"arcl 0.1.0

pub port FluidIn {
    domain: Fluid,
    dir: In,
    effort: Pressure,
    flow: MassFlow,
}

pub port FluidOut {
    domain: Fluid,
    dir: Out,
    effort: pressure,
    flow: mass_flow,
}

pub part turbopump_stage(mdot: MassFlow, head: Pressure) {
    port inlet: FluidIn
    port outlet: FluidOut
    let clearance: Length = 0.25 mm per "ISO 286-2:2010#Table-1"
    eq head == head
}
"#;
    mem.write_atomic("stage.arcl", stage.as_bytes()).unwrap_or(());

    let human = run_cli(&args(&["check", "stage.arcl"]), &mut mem);
    assert_eq!(human.exit_code, EXIT_OK, "stderr: {}", human.stderr);
    assert!(human.stdout.contains("air 0.1.0"));
    assert!(human.stdout.contains("seal "));

    let json = run_cli(&args(&["c", "stage.arcl", "--json"]), &mut mem);
    assert_eq!(json.exit_code, EXIT_OK, "stderr: {}", json.stderr);
    assert!(json.stdout.contains("\"ok\":true"));
    assert!(json.stdout.contains("\"seal_id\":"));
    assert!(json.stdout.contains("\"body_id\":"));

    let ex = run_cli(&args(&["check", "stage.arcl"]), &mut mem);
    assert_eq!(ex.exit_code, EXIT_OK, "stderr: {}", ex.stderr);
    assert!(ex.stdout.contains("air 0.1.0"), "stdout: {}", ex.stdout);
    assert!(ex.stdout.contains("seal "), "stdout: {}", ex.stdout);
}

#[test]
fn fmt_check_and_lint_on_memfs() {
    let mut fs = MemFs::new();
    let created = run_cli(&args(&["new", "valve", "--name", "cryo_valve"]), &mut fs);
    assert_eq!(created.exit_code, EXIT_OK, "stderr: {}", created.stderr);
    assert!(fs.exists("valve/package.arcl").unwrap_or(false));
    assert!(fs.exists("valve/cryo_valve.arcl").unwrap_or(false));

    let lint = run_cli(&args(&["check", "valve/cryo_valve.arcl", "--json"]), &mut fs);
    assert_eq!(lint.exit_code, EXIT_OK, "stderr: {}", lint.stderr);
    assert!(lint.stdout.contains("\"ok\":true"));

    fs.write_atomic("messy.arcl", b"pub part Box(w:Length=2mm){invariant w>1mm}\n").unwrap_or(());
    let drift = run_cli(&args(&["fmt", "messy.arcl", "--check"]), &mut fs);
    assert_eq!(drift.exit_code, EXIT_FAIL);
}

#[test]
fn map_show_and_guide() {
    let mut mem = MemFs::new();
    let pump_src = r#"arcl 0.1.0
pub part LoxTurbopump(delta_p: Pressure = 14 MPa assumed "seal differential") {
    port suction: Duct
    port discharge: Duct
    invariant delta_p > 0 MPa, "positive"
}
"#;
    mem.write_atomic("pump.arcl", pump_src.as_bytes()).unwrap_or(());
    let map = run_cli(
        &args(&["show", "pump.arcl", "--ports", "--assumptions"]),
        &mut mem,
    );
    assert_eq!(map.exit_code, EXIT_OK, "stderr: {}", map.stderr);
    assert!(map.stdout.contains("ports:"));
    assert!(map.stdout.contains("assumptions:"));

    let show = run_cli(
        &args(&["show", "--sig", "--ports", "LoxTurbopump", "pump.arcl"]),
        &mut mem,
    );
    assert_eq!(show.exit_code, EXIT_OK, "stderr: {}", show.stderr);
    assert!(show.stdout.contains("part LoxTurbopump"));

    let mut fs = match repo_fs() {
        Ok(fs) => fs,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let g = run_cli(&args(&["guide", "list"]), &mut fs);
    assert_eq!(g.exit_code, EXIT_OK);
    assert!(g.stdout.contains("formats"));
    assert!(g.stdout.contains("per"));
}

#[test]
fn build_emits_into_memfs() {
    let mut fs = MemFs::new();
    let src = "arcl 0.1.0\n\npub part Housing(wall: length = 4 mm given \"spec\") {\n    invariant wall >= 2 mm, \"min wall\"\n}\n";
    fs.write_atomic("housing.arcl", src.as_bytes()).unwrap_or(());

    let out = run_cli(
        &args(&["build", "housing.arcl", "--emit", "ir,bom,dossier,wat,glb,step", "-o", "out"]),
        &mut fs,
    );
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    assert!(out.stdout.contains("world_digest="));
    assert!(fs.exists("out/housing.glb").unwrap_or(false));
    let sheet = run_cli(&args(&["build", "housing.arcl", "--emit", "svg", "-o", "out"]), &mut fs);
    assert_eq!(sheet.exit_code, EXIT_FAIL, "a part with no solid gets no sheet");
    assert!(!fs.exists("out/housing.svg").unwrap_or(true));
    assert!(fs.exists("out/housing.step").unwrap_or(false));
}

#[test]
fn import_export_and_rewrite_flow() {
    let mut fs = MemFs::new();
    let src = "arcl 0.1.0\n\npub part Seal(d: Length = 40 mm per \"ISO 286-2#Table-1\") {\n    invariant d >= 20 mm, \"min bore\"\n}\n";
    fs.write_atomic("seal.arcl", src.as_bytes()).unwrap_or(());

    let dry = run_cli(
        &args(&["check", "seal.arcl", "--fix", "--body", "ISO", "--code", "286-2", "--edition", "2010", "--dry-run"]),
        &mut fs,
    );
    assert_eq!(dry.exit_code, EXIT_OK, "stderr: {}", dry.stderr);
    assert!(dry.stdout.contains("applied=false"));
    let before = String::from_utf8(fs.read("seal.arcl").unwrap_or_default()).unwrap_or_default();
    assert!(!before.contains("286-2:2010"));

    let applied = run_cli(
        &args(&["check", "seal.arcl", "--fix", "--body", "ISO", "--code", "286-2", "--edition", "2010"]),
        &mut fs,
    );
    assert_eq!(applied.exit_code, EXIT_OK, "stderr: {}", applied.stderr);
    assert!(applied.stdout.contains("applied=true"));
    let after = String::from_utf8(fs.read("seal.arcl").unwrap_or_default()).unwrap_or_default();
    assert!(after.contains("286-2:2010"));

    let exp = run_cli(&args(&["build", "seal.arcl", "--into", "seal.step"]), &mut fs);
    assert_eq!(exp.exit_code, EXIT_OK, "stderr: {}", exp.stderr);
    assert!(fs.exists("seal.step").unwrap_or(false));

    let imp_dry = run_cli(&args(&["import", "seal.step", "--dry-run", "--report"]), &mut fs);
    assert_eq!(imp_dry.exit_code, EXIT_OK, "stderr: {}", imp_dry.stderr);
    assert!(imp_dry.stdout.contains("import --dry-run"));
    assert!(imp_dry.stdout.contains("step"));

    let imp = run_cli(&args(&["import", "seal.step", "-o", "imported.arcl", "--report"]), &mut fs);
    assert_eq!(imp.exit_code, EXIT_OK, "stderr: {}", imp.stderr);
    assert!(fs.exists("imported.arcl").unwrap_or(false));
}

#[test]
fn exit_codes_for_bad_units_and_usage() {
    let mut fs = MemFs::new();
    let bad = "arcl 0.1.0\n\npub part Bad() {\n    let x: length = 10 s\n}\n";
    fs.write_atomic("bad.arcl", bad.as_bytes()).unwrap_or(());
    let fail = run_cli(&args(&["check", "bad.arcl"]), &mut fs);
    assert_eq!(fail.exit_code, EXIT_FAIL, "stdout: {} stderr: {}", fail.stdout, fail.stderr);

    let bogus = "arcl 0.1.0\n\npub part Bogus() {\n    let x: length = 99 FooBogus\n}\n";
    fs.write_atomic("bogus.arcl", bogus.as_bytes()).unwrap_or(());
    let bogus_fail = run_cli(&args(&["check", "bogus.arcl"]), &mut fs);
    assert_eq!(bogus_fail.exit_code, EXIT_FAIL, "stdout: {} stderr: {}", bogus_fail.stdout, bogus_fail.stderr);
    assert!(bogus_fail.stderr.contains("FooBogus"), "stderr: {}", bogus_fail.stderr);

    let bad_flag = run_cli(&args(&["--nonexistent-flag"]), &mut fs);
    assert_eq!(bad_flag.exit_code, EXIT_USAGE);

    let missing = run_cli(&args(&["check", "does_not_exist.arcl"]), &mut fs);
    assert_eq!(missing.exit_code, EXIT_USAGE);

    let bad_prof = run_cli(&args(&["build", "bad.arcl", "--profile", "bogus"]), &mut fs);
    assert_eq!(bad_prof.exit_code, EXIT_USAGE);

    let bad_test = run_cli(&args(&["test", "bad.arcl", "flt", "extra"]), &mut fs);
    assert_eq!(bad_test.exit_code, EXIT_USAGE);

    let bad_prove = run_cli(&args(&["test", "bad.arcl", "--bogus"]), &mut fs);
    assert_eq!(bad_prove.exit_code, EXIT_USAGE);

    fs.write_atomic("broken.arcl", b"pub part Broken( {\n").unwrap_or(());
    assert_eq!(run_cli(&args(&["fmt", "broken.arcl", "--check"]), &mut fs).exit_code, EXIT_FAIL);
    assert_eq!(run_cli(&args(&["check", "broken.arcl"]), &mut fs).exit_code, EXIT_FAIL);
    assert_eq!(run_cli(&args(&["test", "broken.arcl"]), &mut fs).exit_code, EXIT_FAIL);
    assert_eq!(run_cli(&args(&["test", "broken.arcl"]), &mut fs).exit_code, EXIT_FAIL);
}

#[test]
fn map_show_all_decls_and_per_provenance() {
    let mut fs = MemFs::new();
    let src = r#"arcl 0.1.0

pub type Wall = Length where self >= 2 mm
pub unit bar = 100 kPa
pub enum Mode { A, B }
pub trait Env { temp: Temp }
pub layer Cryo: Env { temp = 90 K }
pub port Duct { effort: Pressure, flow: MassFlow }
pub fn area(r: Length) -> Area { r * r }
pub invariant wall_ok(w: Length) assumed "draft" { w >= 2 mm }
pub prop positive(w: Length in 1 mm..10 mm) per "ISO 286-2:2010#Table-1" { w > 0 mm }
pub spec MySpec per ["NASA-STD-5012B:2019#4.2", "ISO 286-2:2010#Table-1"] {
    invariant w >= 2 mm assumed "tbd", "min wall"
}
/// Nested fixture part.
pub part Nested(x: Length = 4 mm given "spec", flag: bool = true) {
    case nominal {
        @tag("case")
        port p_case: Duct
        let c: Length = 2 mm assumed "case_guess"
    }
    if flag {
        port p_in: Duct
        let t: Length = 2 mm assumed "guess"
        invariant t >= 1 mm assumed "inv_guess", "check"
    } else {
        port p_alt: Duct
    }
}
pub part Clean(y: Length = 4 mm given "clean") {
    let z: Length = 2 mm given "clean"
}
test "smoke" {
    let a = 1 mm assumed "temp"
    invariant a > 0 mm, "ok"
}
"#;
    fs.write_atomic("all.arcl", src.as_bytes()).unwrap_or(());

    let map = run_cli(&args(&["show", "all.arcl"]), &mut fs);
    assert_eq!(map.exit_code, EXIT_OK, "stderr: {}", map.stderr);
    for decl in [
        "type Wall", "unit bar", "enum Mode", "trait Env", "layer Cryo", "port Duct", "fn area",
        "invariant wall_ok", "prop positive", "spec MySpec", "part Nested", "test smoke",
    ] {
        assert!(map.stdout.contains(decl), "missing `{decl}` in: {}", map.stdout);
    }
    assert!(map.stdout.contains("Nested.p_case:Duct"));
    assert!(map.stdout.contains("Nested.c"));
    assert!(map.stdout.contains("Nested.p_in:Duct"));
    assert!(map.stdout.contains("Nested.p_alt:Duct"));
    assert!(map.stdout.contains("Nested.t"));
    assert!(map.stdout.contains("Nested.invariant"));
    assert!(map.stdout.contains("MySpec.invariant"));
    assert!(map.stdout.contains("invariant wall_ok"));
    assert!(map.stdout.contains("smoke.a"));

    for (sym, kind) in [
        ("Wall", "type"), ("bar", "unit"), ("Mode", "enum"), ("Env", "trait"), ("Cryo", "layer"),
        ("Duct", "port"), ("area", "fn"), ("wall_ok", "invariant"), ("positive", "prop"),
        ("MySpec", "spec"), ("Nested", "part"), ("smoke", "test"),
    ] {
        let shown = run_cli(&args(&["show", sym, "all.arcl", "--json"]), &mut fs);
        assert_eq!(shown.exit_code, EXIT_OK, "show {sym} stderr: {}", shown.stderr);
        assert!(shown.stdout.contains(&format!("\"kind\":\"{kind}\"")), "{}", shown.stdout);
    }

    let docs = run_cli(&args(&["show", "--docs", "Nested", "all.arcl"]), &mut fs);
    assert_eq!(docs.exit_code, EXIT_OK, "stderr: {}", docs.stderr);
    assert!(docs.stdout.contains("docs: Nested fixture part."), "{}", docs.stdout);

    let spec_s = run_cli(&args(&["show", "MySpec", "all.arcl", "--json"]), &mut fs);
    assert!(spec_s.stdout.contains("\"norm_refs\":2"), "{}", spec_s.stdout);

    let clean = run_cli(&args(&["show", "Clean", "all.arcl", "--json"]), &mut fs);
    assert_eq!(clean.exit_code, EXIT_OK);
    assert!(clean.stdout.contains("\"norm_refs\":0"), "leaked per refs: {}", clean.stdout);

    let prop_s = run_cli(&args(&["show", "positive", "all.arcl", "--json"]), &mut fs);
    assert!(prop_s.stdout.contains("\"norm_refs\":1"), "{}", prop_s.stdout);

    let prove_strict = run_cli(&args(&["test", "all.arcl", "--strict-assumptions"]), &mut fs);
    assert_eq!(prove_strict.exit_code, EXIT_FAIL, "stdout: {}", prove_strict.stdout);
}

#[test]
fn guides_json_escape_import_and_pkg() {
    let mut fs = MemFs::new();
    for topic in ["list", "cli", "syntax", "units", "formats", "per"] {
        let g = run_cli(&args(&["guide", topic]), &mut fs);
        assert_eq!(g.exit_code, EXIT_OK, "topic {topic} stderr: {}", g.stderr);
        for legacy in ["Looks/", "Lifts/", "  read ", "  look ", "  lift ", "  keep ", "  probe "] {
            assert!(!g.stdout.contains(legacy), "legacy `{legacy}` in {topic}: {}", g.stdout);
        }
    }
    let syn = run_cli(&args(&["guide", "syntax"]), &mut fs).stdout;
    for kw in [
        "arcl", "use", "as", "pub", "package", "workspace", "part", "port", "fn", "type",
        "enum", "trait", "layer", "unit", "let", "solve", "eq", "rel", "connect", "join",
        "invariant", "prop", "spec", "test", "requires", "ensures", "needs", "provide", "if",
        "else", "match", "for", "in", "where", "self", "case", "forall", "exists", "minimize",
        "maximize", "given", "measured", "assumed", "per", "true", "false",
    ] {
        assert!(syn.contains(kw), "syntax guide missing kw `{kw}`");
    }
    for op in [
        "&&", "||", "!", "==", "!=", "<", "<=", ">", ">=", "+", "-", "*", "/", "^",
        "..", "..=", "->", "=>", "|>", "@", "+-", "#",
    ] {
        assert!(syn.contains(op), "syntax guide missing op `{op}`");
    }
    assert!(syn.contains("layer") && syn.contains("needs") && syn.contains("provide"));
    assert!(syn.contains("Option B") && syn.contains("newline-separated"));
    assert!(syn.contains("#anchor") && syn.contains("TopoId"));
    let units_g = run_cli(&args(&["guide", "units"]), &mut fs).stdout;
    assert!(units_g.contains("(+0.05 mm / -0.02 mm)"));
    let cli_g = run_cli(&args(&["guide", "cli"]), &mut fs).stdout;
    assert!(cli_g.contains("arc-dev gen-sig") && cli_g.contains("--docs"));

    let tricky = "a\"b\\c\nd.arcl";
    fs.write_atomic(tricky, b"arcl 0.1.0\n\npub part X() {\n    let y: Length = 1 s\n}\n").unwrap_or(());
    let j = run_cli(&args(&["check", tricky, "--json"]), &mut fs);
    assert_eq!(j.exit_code, EXIT_FAIL);
    assert!(j.stdout.contains("a\\\"b\\\\c\\nd.arcl"), "bad json escape: {}", j.stdout);

    let seal = "arcl 0.1.0\n\npub part S() {\n    let d: Length = 10 mm given \"ok\"\n}\n";
    fs.write_atomic("my-part.arcl", seal.as_bytes()).unwrap_or(());
    let exp = run_cli(&args(&["build", "my-part.arcl", "--emit", "STEP", "--into", "my-part.step"]), &mut fs);
    assert_eq!(exp.exit_code, EXIT_OK, "stderr: {}", exp.stderr);
    let imp = run_cli(&args(&["import", "my-part.step", "-o", "my_part_in.arcl"]), &mut fs);
    assert_eq!(imp.exit_code, EXIT_OK, "stderr: {}", imp.stderr);
    let chk = run_cli(&args(&["check", "my_part_in.arcl"]), &mut fs);
    assert_eq!(chk.exit_code, EXIT_OK, "stderr: {}", chk.stderr);

    let manifest = "arcl 0.1.0\n\npackage {\n    display_name = \"fake\",\n    name = \"real_pkg\",\n    version = \"0.2.0\",\n    deps = [\"std\"],\n}\n";
    fs.write_atomic("ws/package.arcl", manifest.as_bytes()).unwrap_or(());
    let info = run_cli(&args(&["pkg", "info", "ws", "--json"]), &mut fs);
    assert_eq!(info.exit_code, EXIT_OK, "stderr: {}", info.stderr);
    assert!(info.stdout.contains("\"name\":\"real_pkg\""), "{}", info.stdout);
    assert!(info.stdout.contains("\"version\":\"0.2.0\""), "{}", info.stdout);
    let why = run_cli(&args(&["pkg", "why", "std", "ws"]), &mut fs);
    assert_eq!(why.exit_code, EXIT_OK, "stderr: {}", why.stderr);
    assert!(why.stdout.contains("real_pkg -> std"), "{}", why.stdout);
}

#[test]
fn map_docs_human_and_json() {
    let mut fs = MemFs::new();
    let src = "//! First doc line.\n//! Second doc line.\narcl 0.1.0\n\npub part P() {\n    let x = 1 mm\n}\n";
    fs.write_atomic("mod.arcl", src.as_bytes()).unwrap_or(());

    let human = run_cli(&args(&["show", "--docs", "mod.arcl"]), &mut fs);
    assert_eq!(human.exit_code, EXIT_OK, "stderr: {}", human.stderr);
    assert!(human.stdout.contains("docs: First doc line. Second doc line."), "{}", human.stdout);
    assert!(!human.stdout.contains("outline:"), "{}", human.stdout);

    let json = run_cli(&args(&["show", "--docs", "mod.arcl", "--json"]), &mut fs);
    assert_eq!(json.exit_code, EXIT_OK, "stderr: {}", json.stderr);
    assert!(json.stdout.contains("\"docs\":[\"First doc line.\",\"Second doc line.\"]"), "{}", json.stdout);
}

#[test]
fn old_commands_exit_2_and_name_the_new_one() {
    let mut fs = MemFs::new();
    for (old, new) in [
        ("lint", "arc check"),
        ("rewrite", "arc check --fix"),
        ("prove", "arc test"),
        ("verify", "arc test"),
        ("link", "arc build --emit air"),
        ("export", "arc build --into FILE"),
        ("gate", "arc build --release"),
        ("playground", "arc run"),
        ("map", "arc show"),
        ("skill", "arc guide"),
        ("--skill", "arc guide"),
    ] {
        let out = run_cli(&args(&[old, "--help"]), &mut fs);
        assert_eq!(out.exit_code, EXIT_USAGE, "{old}: {}", out.stdout);
        assert_eq!(out.stderr, format!("error: usage error: `arc {old}` is now `{new}`\n"));
    }
}

#[test]
fn build_takes_air_and_guide_takes_the_agent_pages() {
    let mut fs = MemFs::new();
    assert!(fs.write_atomic("a.arcl", b"arcl 0.1.0\npub part A() {}\n").is_ok());
    let air = run_cli(&args(&["build", "a.arcl", "--emit", "air", "-o", "out.air"]), &mut fs);
    assert_eq!(air.exit_code, EXIT_OK, "stderr: {}", air.stderr);
    assert!(fs.read("out.air").is_ok());
    let page = run_cli(&args(&["guide", "quick"]), &mut fs);
    assert_eq!(page.exit_code, EXIT_OK, "stderr: {}", page.stderr);
    assert!(page.stdout.contains("Cheat Card"), "{}", page.stdout);
}

#[test]
fn release_refuses_a_bad_sheet_and_build_only_warns() {
    let mut fs = MemFs::new();
    let src = "arcl 0.1.0\npub part A(wall: length = 4 mm assumed \"guess\") {}\n";
    assert!(fs.write_atomic("a.arcl", src.as_bytes()).is_ok());
    let strict = run_cli(&args(&["check", "a.arcl", "--strict-release"]), &mut fs);
    assert_eq!(strict.exit_code, EXIT_FAIL, "{}", strict.stdout);
    let release = run_cli(&args(&["build", "a.arcl", "--release"]), &mut fs);
    assert_eq!(release.exit_code, EXIT_OK, "{}", release.stderr);
}
