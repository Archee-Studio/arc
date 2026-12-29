use std::fmt::Write as _;

use arc_compiler::eval::{EvalConfig, Evaluator, Program, Scope, Value};
use arc_compiler::lint::{LintConfig, lint_named_file};
use arc_compiler::syntax::{Expr, File, ItemKind, parse};
use arc_sys::fs::Fs;
use arc_sys::io::Severity;

use crate::args::{GlobalOpts, TestArgs};
use crate::cmd::prove::{PropRow, prove_prop, props};
use crate::error::{DriveError, EXIT_FAIL};
use crate::files::{collect_arcl_files, read_source_with_embedded, read_utf8, resolve_primary_arcl};
use crate::render::{CliOutput, OutputFormat, json_escape};
use crate::verify::geom::{Tally, VerifyOpts, check_geometry};

const DEFAULT_STEPS: usize = 37;

struct TestRow {
    file: String,
    name: String,
    ok: bool,
    reason: String,
}

#[derive(Default)]
struct Run {
    tests: Vec<TestRow>,
    proofs: Vec<PropRow>,
    lean_files: Vec<String>,
    assumption_errors: Vec<String>,
    checks: Vec<(String, &'static str, Tally)>,
    geometry: Vec<String>,
    errs: String,
    broken: bool,
}

impl Run {
    fn failed_now(&self) -> bool {
        self.broken
            || self.tests.iter().any(|t| !t.ok)
            || self.proofs.iter().any(|p| p.outcome == "counterexample")
            || !self.assumption_errors.is_empty()
    }

    fn counts(&self) -> (usize, usize, usize) {
        let mut passed = self.tests.iter().filter(|t| t.ok).count();
        let mut failed = self.tests.len().saturating_sub(passed);
        let mut not_run = 0_usize;
        for p in &self.proofs {
            match p.outcome {
                "proved" => passed = passed.saturating_add(1),
                "counterexample" => failed = failed.saturating_add(1),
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

    fn run_tests(&mut self, fs: &dyn Fs, file: &str, ast: &File, args: &TestArgs) {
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
            let block = Expr::Block { stmts: t.body.clone(), tail: None, span: t.span };
            let mut ev = Evaluator::of(prog.clone(), EvalConfig::default());
            let mut sc = Scope::root(format!("{file}::{}", t.name));
            let (ok, reason) = match ev.eval_expr(&mut sc, &block) {
                Ok(Value::Bool(true)) => (true, String::new()),
                Ok(Value::Bool(false)) => (false, "invariant evaluated to false".to_owned()),
                Ok(v) => (false, format!("expected bool, got {}", v.kind_name())),
                Err(e) => (false, e.to_string()),
            };
            self.tests.push(TestRow { file: file.to_owned(), name: t.name.clone(), ok, reason });
            if !ok && args.fail_fast {
                return;
            }
        }
    }

    fn run_file(&mut self, fs: &mut dyn Fs, file: &str, args: &TestArgs) -> Result<(), DriveError> {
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
        self.run_tests(fs, file, &parsed.file, args);
        if args.strict_assumptions {
            for f in &lint_named_file(file, &source, &LintConfig::strict_release()).findings {
                if f.diagnostic.severity == Severity::Error {
                    let text = format!("{file}: error[{}]: {}", f.rule.code(), f.diagnostic.message);
                    let _w = writeln!(&mut self.errs, "{text}");
                    self.assumption_errors.push(text);
                }
            }
        }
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

    fn run_geometry(&mut self, fs: &dyn Fs, file: &str, args: &TestArgs, global: &GlobalOpts) {
        let opts = VerifyOpts {
            fea: args.fea,
            steps: args.steps.unwrap_or(DEFAULT_STEPS),
            clearance_mm: args.clearance_mm.unwrap_or(0.0),
            max_bodies: args.max_bodies,
        };
        match check_geometry(fs, file, opts, global) {
            Ok(found) => {
                self.errs.push_str(&found.output.stderr);
                self.broken |= found.output.exit_code != 0;
                self.geometry.push(found.output.stdout);
                for (check, tally) in found.checks {
                    self.checks.push((file.to_owned(), check, tally));
                }
            }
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
    let asked = args.fea || args.steps.is_some() || args.clearance_mm.is_some() || args.max_bodies.is_some();
    Ok(match files {
        [only] => vec![only.clone()],
        _ if !asked => Vec::new(),
        _ if args.paths.len() <= 1 => vec![resolve_primary_arcl(fs, args.paths.first().map(String::as_str))?],
        _ => files.to_vec(),
    })
}

pub fn cmd_test(fs: &mut dyn Fs, args: &TestArgs, global: &GlobalOpts) -> Result<CliOutput, DriveError> {
    let files = collect_arcl_files(fs, &args.paths)?;
    if files.is_empty() {
        return Err(DriveError::MissingFile("no .arcl files to test".to_owned()));
    }
    let mut run = Run::default();
    for file in &files {
        run.run_file(fs, file, args)?;
        if args.fail_fast && run.failed_now() {
            break;
        }
    }

    let targets = geometry_targets(fs, &files, args)?;
    if args.fail_fast && run.failed_now() {
        run.skip_geometry("stopped at the first failure (-x)");
    } else if args.filter.is_some() {
        run.skip_geometry("--filter selects tests and proofs only");
    } else if targets.is_empty() {
        run.skip_geometry(&format!("{} files given; name one file to run it", files.len()));
    } else {
        for file in &targets {
            run.run_geometry(fs, file, args, global);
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
    let any_fail = failed > 0 || run.broken || !run.assumption_errors.is_empty();
    let code = if any_fail { EXIT_FAIL } else { 0 };
    let token = args.replay.clone().unwrap_or_else(|| format!("seed:{}", args.seed));
    if global.format == OutputFormat::Json {
        return CliOutput::fail(code, report_json(run, files.len(), &token, any_fail), run.errs.clone());
    }
    let many = files.len() > 1;
    let head = match files {
        [only] => only.clone(),
        _ => format!("{} files", files.len()),
    };
    let mut out = format!("test {head} (replay {token}): {passed} passed, {failed} failed, {not_run} not run\n");
    let named = |file: &str, name: &str| if many { format!("{file}::{name}") } else { name.to_owned() };
    for t in &run.tests {
        line(&mut out, if t.ok { "ok" } else { "FAIL" }, &named(&t.file, &t.name), &t.reason);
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
        format!("{{\"file\":{},\"name\":{},\"ok\":{},\"reason\":{}}}", json_escape(&t.file), json_escape(&t.name), t.ok, json_escape(&t.reason))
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
    let assumptions = list(run.assumption_errors.iter().map(|m| json_escape(m)));
    let geometry = list(run.geometry.iter().map(|g| g.trim().to_owned()));
    format!(
        "{{\"ok\":{},\"files\":{files},\"passed\":{passed},\"failed\":{failed},\"not_run\":{not_run},\"replay\":{},\"tests\":[{tests}],\"proofs\":[{proofs}],\"checks\":[{checks}],\"lean_files\":[{lean}],\"assumption_errors\":[{assumptions}],\"geometry\":[{geometry}]}}\n",
        !any_fail,
        json_escape(token),
    )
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
        let src = "arcl 0.1.0\npub prop ok_p(w: Length in 1 mm..10 mm) { w > 0 mm }\npub prop bad_p(w: Length in 1 mm..10 mm) { w > 5 mm }\npub prop unk_s(w: Length in 0 mm..5 mm) { w > 0 mm }\npub prop u_call(x: Ratio in 0..1) { sin(x) <= 1 }\npub prop u_unb(x: Ratio) { x >= 0 }\npub prop u_dim(w: Length in 1 mm..10 mm) { w > 0 s }\n";
        fs.write_atomic("p.arcl", src.as_bytes()).map_err(|e| e.to_string())?;
        let out = test(&mut fs, &["p.arcl", "--export-lean", "lean"]);
        if out.exit_code != EXIT_FAIL { return Err(format!("exit {}", out.exit_code)); }
        for n in ["\"ok_p\",\"outcome\":\"proved\"", "\"bad_p\",\"outcome\":\"counterexample\"", "\"unk_s\",\"outcome\":\"unknown\"", "\"u_call\",\"outcome\":\"unsupported\",\"boxes_checked\":0", "\"u_unb\",\"outcome\":\"unsupported\",\"boxes_checked\":0", "\"u_dim\",\"outcome\":\"unsupported\",\"boxes_checked\":0", "\"passed\":1,\"failed\":1,\"not_run\":7"] {
            if !out.stdout.contains(n) { return Err(format!("missing {n} in {}", out.stdout)); }
        }
        let lean = String::from_utf8(fs.read("lean/ok_p.lean").map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if !lean.contains("(w : Real)") || !lean.contains("0.001") || !lean.contains("0.01") { return Err(lean); }
        fs.write_atomic("e.arcl", b"arcl 0.1.0\npub part P() {}\n").map_err(|e| e.to_string())?;
        let e = test(&mut fs, &["e.arcl"]);
        if e.exit_code != 0 || !e.stdout.contains("\"proofs\":[]") { return Err(e.stdout); }
        Ok(())
    }

    #[test]
    fn test_lets_and_errors() -> Result<(), String> {
        let mut fs = MemFs::new();
        let src = "arcl 0.1.0\ntest \"ok\" {\n let a = 2 mm\n let b = 3 mm\n invariant a + b == 5 mm, \"sum\"\n}\ntest \"err\" {\n invariant missing > 0, \"bad\"\n}\ntest \"nb\" {\n invariant 42, \"bad\"\n}\n";
        fs.write_atomic("t.arcl", src.as_bytes()).map_err(|e| e.to_string())?;
        let out = test(&mut fs, &["t.arcl"]);
        if out.exit_code != EXIT_FAIL || !out.stdout.contains("\"passed\":1,\"failed\":2") { return Err(out.stdout); }
        Ok(())
    }

    #[test]
    fn test_resolves_embedded_std_and_norms() -> Result<(), String> {
        let mut fs = MemFs::new();
        let src = "arcl 0.1.0\nuse std.mcad.fasteners.key.{key_for, key_width}\nuse pkg.norms.iso.iso.{IsoTolClass}\ntest \"std_key\" {\n invariant key_width(key_for(40 mm)) == 12 mm, \"key\"\n}\n";
        fs.write_atomic("design/verify.arcl", src.as_bytes()).map_err(|e| e.to_string())?;
        let out = test(&mut fs, &["design/verify.arcl"]);
        if out.exit_code != 0 || !out.stdout.contains("\"passed\":1,\"failed\":0") { return Err(format!("{}{}", out.stdout, out.stderr)); }
        Ok(())
    }

    #[test]
    fn several_files_leave_assembly_checks_not_run() -> Result<(), String> {
        let mut fs = MemFs::new();
        fs.write_atomic("a.arcl", b"arcl 0.1.0\npub part A() {}\n").map_err(|e| e.to_string())?;
        fs.write_atomic("b.arcl", b"arcl 0.1.0\npub part B() {}\n").map_err(|e| e.to_string())?;
        let out = test(&mut fs, &["a.arcl", "b.arcl"]);
        if out.exit_code != 0 || !out.stdout.contains("\"passed\":0,\"failed\":0,\"not_run\":3") { return Err(out.stdout); }
        Ok(())
    }
}
