use std::io::{IsTerminal as _, Write as _};
use std::process::ExitCode;

use arc_cli::run_cli;
use arc_sys::fs::NativeFs;

fn wants_auto_json(args: &[String]) -> bool {
    if std::io::stdout().is_terminal() {
        return false;
    }
    !args.iter().any(|arg| {
        arg == "--json"
            || arg == "--format"
            || arg.starts_with("--format=")
            || arg == "-h"
            || arg == "--help"
            || arg == "--help-all"
            || arg == "-V"
            || arg == "--version"
            || arg == "lsp"
            || arg == "mcp"
    }) && !args.windows(2).any(|w| {
        matches!(w.first().map(String::as_str), Some("--with"))
            && matches!(w.get(1).map(String::as_str), Some("lsp" | "mcp"))
    }) && !args.iter().any(|arg| arg == "--with=lsp" || arg == "--with=mcp")
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if wants_auto_json(&args) {
        args.insert(0, "--format=json".to_owned());
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let mut fs = match NativeFs::new(cwd) {
        Ok(fs) => fs,
        Err(err) => {
            let mut h = std::io::stderr().lock();
            let _w = writeln!(h, "error: filesystem init failed: {err}");
            return ExitCode::from(4);
        }
    };
    let out = run_cli(&args, &mut fs);
    if !out.stdout.is_empty() {
        let mut h = std::io::stdout().lock();
        let _w = h.write_all(out.stdout.as_bytes());
    }
    if !out.stderr.is_empty() {
        let mut h = std::io::stderr().lock();
        let _w = h.write_all(out.stderr.as_bytes());
    }
    let code = u8::try_from(out.exit_code).unwrap_or(2);
    ExitCode::from(code)
}
