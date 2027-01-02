use std::collections::BTreeMap;
use std::fmt::Write as _;

use arc_compiler::eval::{EvalConfig, FeaAnswer, Program, run_test_with_fea};
use arc_compiler::syntax::{File, ItemKind, parse};
use arc_sys::fs::Fs;

use crate::args::{GlobalOpts, TestArgs};
use crate::cmd::prove::{PropRow, prove_prop, props};
use crate::error::{DriveError, EXIT_FAIL};
use crate::files::{collect_arcl_files, read_source_with_embedded, read_utf8, resolve_primary_arcl};
use crate::render::{CliOutput, OutputFormat, envelope_json, json_escape, toon_kv};

    pub(crate) mod solid;

use solid::{Geometry, SolidOpts, Tally, check_geometry};


struct TestRow {
    file: String,
    name: String,
    ok: bool,
    not_run: bool,
    reason: String,
}

#[derive(Default)]
struct Run {
    tests: Vec<TestRow>,
    proofs: Vec<PropRow>,
    lean_files: Vec<String>,
    checks: Vec<(String, &'static str, Tally)>,
    geometry: Vec<String>,
    errs: String,
    broken: bool,
}

impl Run {
    fn failed_now(&self) -> bool {
        self.broken
            || self.tests.iter().any(|t| !t.ok && !t.not_run)
            || self.proofs.iter().any(|p| p.outcome == "counterexample")
    }

    fn sampled_ok(&self, p: &PropRow) -> bool {
        self.tests.iter().any(|t| t.ok && t.file == p.file && t.name == p.prop)
    }

    fn counts(&self) -> (usize, usize, usize) {
        let mut passed = self.tests.iter().filter(|t| t.ok).count();
        let mut failed = self.tests.iter().filter(|t| !t.ok && !t.not_run).count();
        let mut not_run = self.tests.iter().filter(|t| t.not_run).count();
        for p in &self.proofs {
            match p.outcome {
                "proved" => {}
                "counterexample" if self.sampled_ok(p) => {
                    passed = passed.saturating_sub(1);
                    failed = failed.saturating_add(1);
                }
                "counterexample" => {}
                _ => not_run = not_run.saturating_add(1),
            }
        }
        for (_, _, tally) in &self.checks {
            match tally {
                Tally::Passed => passed = passed.saturating_add(1),
                Tally::Failed(_) => failed = failed.saturating_add(1),
                Tally::NotRun(_) => not_run = not_run.saturating_add(1),
            }
        }
        (passed, failed, not_run)
    }

    fn skip_geometry(&mut self, reason: &str) {
        for check in ["clash", "assembly order", "motion"] {
            self.checks.push((String::new(), check, Tally::NotRun(reason.to_owned())));
        }
    }

    fn run_tests(
        &mut self,
        fs: &dyn Fs,
        file: &str,
        ast: &File,
        args: &TestArgs,
        fea: &BTreeMap<String, Result<FeaAnswer, String>>,
    ) {
        let read = |p: &str| read_source_with_embedded(fs, p);
        let prog = match Program::load(file, &read) {
            Ok(p) => p,
            Err(err) => {
                self.broken = true;
                let _w = writeln!(&mut self.errs, "{file}: error[EVAL]: {err}");
                return;
            }
        };
        for item in &ast.items {
            let ItemKind::Test(t) = &item.kind else { continue };
            if args.filter.as_deref().is_some_and(|f| !t.name.contains(f)) {
                continue;
            }
            let (ok, not_run, reason) = match run_test_with_fea(&prog, t, &format!("{file}::{}", t.name), args.seed, EvalConfig::default(), fea) {
                Ok(()) => (true, false, String::new()),
                Err(why) if why.starts_with("FEA not run:") => (false, true, why),
                Err(why) => (false, false, why),
            };
            self.tests.push(TestRow { file: file.to_owned(), name: t.name.clone(), ok, not_run, reason });
            if !ok && !not_run && args.fail_fast {
                return;
            }
        }
    }

    fn run_file(
        &mut self,
        fs: &mut dyn Fs,
        file: &str,
        args: &TestArgs,
        fea: &BTreeMap<String, Result<FeaAnswer, String>>,
    ) -> Result<(), DriveError> {
        let source = read_utf8(fs, file)?;
        let parsed = parse(&source);
        if !parsed.errors.is_empty() {
            self.broken = true;
            for e in &parsed.errors {
                let (l, c) = e.span.line_col(&source);
                let _w = writeln!(&mut self.errs, "{file}:{l}:{c}: error[PARSE]: {}", e.message);
            }
            return Ok(());
        }
        self.run_tests(fs, file, &parsed.file, args, fea);
        for p in props(&parsed.file) {
            if args.fail_fast && self.failed_now() {
                break;
            }
            if args.filter.as_deref().is_some_and(|f| !p.name.contains(f)) {
                continue;
            }
            let row = prove_prop(fs, file, p, args.export_lean.as_deref(), &mut self.lean_files)?;
            self.proofs.push(row);
        }
        Ok(())
    }

    fn record_geometry(&mut self, file: &str, found: Geometry) {
        self.errs.push_str(&found.output.stderr);
        self.broken |= found.output.exit_code != 0;
        self.geometry.push(found.output.stdout);
        for (check, tally) in found.checks {
            self.checks.push((file.to_owned(), check, tally));
        }
    }

    fn run_geometry(&mut self, fs: &dyn Fs, file: &str, args: &TestArgs, global: &GlobalOpts) {
        let opts = SolidOpts {
            fea: args.fea,
            clearance_mm: args.clearance_mm.unwrap_or(0.0),
            max_bodies: args.max_bodies,
        };
        match check_geometry(fs, file, opts, global) {
            Ok(found) => self.record_geometry(file, found),
            Err(err) => {
                self.checks.push((file.to_owned(), "assembly checks", Tally::Failed(err.to_string())));
            }
        }
    }
}

fn geometry_targets(
    fs: &dyn Fs,
    files: &[String],
    args: &TestArgs,
) -> Result<Vec<String>, DriveError> {
    let asked = args.fea || args.clearance_mm.is_some() || args.max_bodies.is_some();
    Ok(match files {
        [only] => vec![only.clone()],
        _ if !asked => Vec::new(),
        _ if args.paths.len() <= 1 => vec![resolve_primary_arcl(fs, args.paths.first().map(String::as_str))?],
        _ => files.to_vec(),
    })
}

pub(crate) fn fea_answers(geometry: &Geometry) -> BTreeMap<String, Result<FeaAnswer, String>> {
    let mut map = BTreeMap::new();
    for each in &geometry.fea {
        let key = each.part.rsplit('.').next().unwrap_or(&each.part).to_ascii_lowercase();
        let val = match &each.found {
            Ok(found) => match found.doubt() {
                Some(why) => Err(why),
                None => Ok(FeaAnswer {
                    stress_mpa: found.fine.stress_mpa,
                    moved_mm: found.fine.moved_mm,
                    limit_mpa: found.limit_mpa,
                    reserve: found.reserve(),
                }),
            },
            Err(why) => Err(why.clone()),
        };
        let _ = map.insert(key, val);
    }
    map
}

pub fn cmd_test(fs: &mut dyn Fs, args: &TestArgs, global: &GlobalOpts) -> Result<CliOutput, DriveError> {
    let files = collect_arcl_files(fs, &args.paths)?;
    if files.is_empty() {
        return Err(DriveError::MissingFile("no .arcl files to test".to_owned()));
    }
    let targets = geometry_targets(fs, &files, args)?;
    let mut precomputed: BTreeMap<String, Result<Geometry, DriveError>> = BTreeMap::new();
    let mut run = Run::default();
    let empty_fea = BTreeMap::new();
    for file in &files {
        let fea = if args.fea && args.filter.is_none() && targets.contains(file) {
            let opts = SolidOpts {
                fea: true,
                clearance_mm: args.clearance_mm.unwrap_or(0.0),
                max_bodies: args.max_bodies,
            };
            let res = check_geometry(fs, file, opts, global);
            let map = res.as_ref().ok().map(fea_answers).unwrap_or_default();
            let _ = precomputed.insert(file.clone(), res);
            map
        } else {
            empty_fea.clone()
        };
        run.run_file(fs, file, args, &fea)?;
        if args.fail_fast && run.failed_now() {
            break;
        }
    }

    if args.fail_fast && run.failed_now() {
        run.skip_geometry("stopped at the first failure (-x)");
    } else if args.filter.is_some() {
        run.skip_geometry("--filter selects tests and proofs only");
    } else if targets.is_empty() {
        run.skip_geometry(&format!("{} files given; name one file to run it", files.len()));
    } else {
        for file in &targets {
            match precomputed.remove(file) {
                Some(Ok(found)) => run.record_geometry(file, found),
                Some(Err(err)) => run.checks.push((file.to_owned(), "assembly checks", Tally::Failed(err.to_string()))),
                None => run.run_geometry(fs, file, args, global),
            }
        }
    }
    Ok(report(&run, &files, args, global))
}

fn status(tally: &Tally) -> (&'static str, &str) {
    match tally {
        Tally::Passed => ("ok", ""),
        Tally::Failed(why) => ("FAIL", why),
        Tally::NotRun(why) => ("not run", why),
    }
}

fn line(out: &mut String, label: &str, name: &str, reason: &str) {
    if reason.is_empty() {
        let _w = writeln!(out, "  [{label}] {name}");
    } else {
        let _w = writeln!(out, "  [{label}] {name}: {reason}");
    }
}

fn report(run: &Run, files: &[String], args: &TestArgs, global: &GlobalOpts) -> CliOutput {
    let (passed, failed, not_run) = run.counts();
    let any_fail = failed > 0 || run.broken;
    let code = if any_fail { EXIT_FAIL } else { 0 };
    let token = args.replay.clone().unwrap_or_else(|| format!("seed:{}", args.seed));
    if global.format == OutputFormat::Json {
        return CliOutput::fail(code, report_json(run, files.len(), &token, any_fail), run.errs.clone());
    }
    if global.format == OutputFormat::Toon {
        return CliOutput::fail(
            code,
            toon_kv(&[
                ("verb", "test".to_owned()),
                ("ok", (!any_fail).to_string()),
                ("files", files.len().to_string()),
                ("passed", passed.to_string()),
                ("failed", failed.to_string()),
                ("not_run", not_run.to_string()),
                ("replay", token),
            ]),
            run.errs.clone(),
        );
    }
    let many = files.len() > 1;
    let head = match files {
        [only] => only.clone(),
        _ => format!("{} files", files.len()),
    };
    let mut out = format!("test {head} (replay {token}): {passed} passed, {failed} failed, {not_run} not run\n");
    let named = |file: &str, name: &str| if many { format!("{file}::{name}") } else { name.to_owned() };
    for t in &run.tests {
        let label = if t.ok { "ok" } else if t.not_run { "not run" } else { "FAIL" };
        line(&mut out, label, &named(&t.file, &t.name), &t.reason);
    }
    let mut unproved = 0_usize;
    for p in &run.proofs {
        let name = format!("proof {}", named(&p.file, &p.prop));
        match p.outcome {
            "proved" => line(&mut out, "ok", &name, ""),
            "counterexample" => line(&mut out, "FAIL", &name, "counterexample"),
            _ if many => unproved = unproved.saturating_add(1),
            other if p.reason.is_empty() => line(&mut out, "not run", &name, other),
            other => line(&mut out, "not run", &name, &format!("{other}: {}", p.reason)),
        }
    }
    if unproved > 0 {
        line(&mut out, "not run", &format!("{unproved} proof(s)"), "unsupported or unknown; name one file to list them");
    }
    for (file, check, tally) in &run.checks {
        let (label, why) = status(tally);
        let name = if file.is_empty() { (*check).to_owned() } else { named(file, check) };
        line(&mut out, label, &name, why);
    }
    for lean in &run.lean_files {
        let _w = writeln!(&mut out, "  lean: {lean}");
    }
    for block in &run.geometry {
        out.push_str(block);
    }
    CliOutput::fail(code, out, run.errs.clone())
}

fn list(items: impl Iterator<Item = String>) -> String {
    items.collect::<Vec<_>>().join(",")
}

fn report_json(run: &Run, files: usize, token: &str, any_fail: bool) -> String {
    let (passed, failed, not_run) = run.counts();
    let tests = list(run.tests.iter().map(|t| {
        let extra = if t.not_run { ",\"status\":\"not run\"" } else { "" };
        format!("{{\"file\":{},\"name\":{},\"ok\":{}{extra},\"reason\":{}}}", json_escape(&t.file), json_escape(&t.name), t.ok, json_escape(&t.reason))
    }));
    let proofs = list(run.proofs.iter().map(|p| {
        let why = if p.reason.is_empty() { String::new() } else { format!(",\"reason\":{}", json_escape(&p.reason)) };
        format!("{{\"prop\":{},\"outcome\":{},\"boxes_checked\":{}{why}}}", json_escape(&p.prop), json_escape(p.outcome), p.boxes)
    }));
    let checks = list(run.checks.iter().map(|(file, check, tally)| {
        let (label, why) = status(tally);
        format!("{{\"file\":{},\"check\":{},\"status\":{},\"reason\":{}}}", json_escape(file), json_escape(check), json_escape(label), json_escape(why))
    }));
    let lean = list(run.lean_files.iter().map(|p| json_escape(p)));
    let geometry = list(run.geometry.iter().map(|g| g.trim().to_owned()));
    let data = format!(
        "{{\"files\":{files},\"passed\":{passed},\"failed\":{failed},\"not_run\":{not_run},\"replay\":{},\"tests\":[{tests}],\"proofs\":[{proofs}],\"checks\":[{checks}],\"lean_files\":[{lean}],\"geometry\":[{geometry}]}}",
        json_escape(token),
    );
    let extra = format!(
        "\"files\":{files},\"passed\":{passed},\"failed\":{failed},\"not_run\":{not_run},\"replay\":{},\"tests\":[{tests}],\"proofs\":[{proofs}],\"checks\":[{checks}],\"lean_files\":[{lean}],\"geometry\":[{geometry}]",
        json_escape(token),
    );
    let errs: Vec<String> = if any_fail && !run.errs.is_empty() {
        run.errs.lines().filter(|l| !l.is_empty()).map(str::to_owned).collect()
    } else {
        Vec::new()
    };
    envelope_json(!any_fail, "test", None, &data, &[], &errs, &extra)
}

#[cfg(test)]
mod tests {
    use crate::error::EXIT_FAIL;
    use crate::run_cli;
    use arc_sys::fs::{Fs, MemFs};

    fn test(fs: &mut MemFs, args: &[&str]) -> crate::CliOutput {
        let mut all = vec!["test".to_owned(), "--json".to_owned()];
        all.extend(args.iter().map(|a| (*a).to_owned()));
        run_cli(&all, fs)
    }

    #[test]
    fn prove_honesty_and_empty() -> Result<(), String> {
        let mut fs = MemFs::new();
        let src = "test \"ok_p\" (w: Length in 1 mm..10 mm) { w > 0 mm }\ntest \"bad_p\" (w: Length in 1 mm..10 mm) { w > 5 mm }\ntest \"unk_s\" (w: Length in 0 mm..5 mm) { w > 0 mm }\ntest \"u_call\" (x: Ratio in 0..1) { sin(x) <= 1 }\ntest \"u_unb\" (x: Ratio) { x >= 0 }\ntest \"u_dim\" (w: Length in 1 mm..10 mm) { w > 0 s }\n";
        fs.write_atomic("p.arcl", src.as_bytes()).map_err(|e| e.to_string())?;
        let out = test(&mut fs, &["p.arcl", "--export-lean", "lean"]);
        if out.exit_code != EXIT_FAIL { return Err(format!("exit {}", out.exit_code)); }
        for n in ["\"ok_p\",\"outcome\":\"proved\"", "\"bad_p\",\"outcome\":\"counterexample\"", "\"unk_s\",\"outcome\":\"unknown\"", "\"u_call\",\"outcome\":\"unsupported\",\"boxes_checked\":0", "\"u_unb\",\"outcome\":\"unsupported\",\"boxes_checked\":0", "\"u_dim\",\"outcome\":\"unsupported\",\"boxes_checked\":0", "\"passed\":2,\"failed\":4,\"not_run\":7"] {
            if !out.stdout.contains(n) { return Err(format!("missing {n} in {}", out.stdout)); }
        }
        let lean = String::from_utf8(fs.read("lean/ok_p.lean").map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if !lean.contains("(w : Real)") || !lean.contains("0.001") || !lean.contains("0.01") { return Err(lean); }
        fs.write_atomic("e.arcl", b"pub part P() {}\n").map_err(|e| e.to_string())?;
        let e = test(&mut fs, &["e.arcl"]);
        if e.exit_code != 0 || !e.stdout.contains("\"proofs\":[]") { return Err(e.stdout); }
        Ok(())
    }

    #[test]
    fn test_lets_and_errors() -> Result<(), String> {
        let mut fs = MemFs::new();
        let src = "test \"ok\" {\n let a = 2 mm\n let b = 3 mm\n require a + b == 5 mm, \"sum\"\n}\ntest \"err\" {\n require missing > 0, \"bad\"\n}\ntest \"nb\" {\n require 42, \"bad\"\n}\n";
        fs.write_atomic("t.arcl", src.as_bytes()).map_err(|e| e.to_string())?;
        let out = test(&mut fs, &["t.arcl"]);
        if out.exit_code != EXIT_FAIL || !out.stdout.contains("\"passed\":1,\"failed\":2") { return Err(out.stdout); }
        Ok(())
    }

    #[test]
    fn test_resolves_embedded_std_and_norms() -> Result<(), String> {
        let mut fs = MemFs::new();
        let src = "use std.mcad.fasteners.key.{key_for, key_width}\nuse pkg.norms.iso.iso.{IsoTolClass}\ntest \"std_key\" {\n require key_width(key_for(40 mm)) == 12 mm, \"key\"\n}\n";
        fs.write_atomic("design/verify.arcl", src.as_bytes()).map_err(|e| e.to_string())?;
        let out = test(&mut fs, &["design/verify.arcl"]);
        if out.exit_code != 0 || !out.stdout.contains("\"passed\":1,\"failed\":0") { return Err(format!("{}{}", out.stdout, out.stderr)); }
        Ok(())
    }

    #[test]
    fn several_files_leave_assembly_checks_not_run() -> Result<(), String> {
        let mut fs = MemFs::new();
        fs.write_atomic("a.arcl", b"pub part A() {}\n").map_err(|e| e.to_string())?;
        fs.write_atomic("b.arcl", b"pub part B() {}\n").map_err(|e| e.to_string())?;
        let out = test(&mut fs, &["a.arcl", "b.arcl"]);
        if out.exit_code != 0 || !out.stdout.contains("\"passed\":0,\"failed\":0,\"not_run\":3") { return Err(out.stdout); }
        Ok(())
    }
}
