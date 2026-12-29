use std::io::Write as _;
use std::process::ExitCode;

use arc_cli::run_cli;
use arc_sys::fs::NativeFs;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let mut fs = match NativeFs::new(cwd) {
        Ok(fs) => fs,
        Err(err) => {
            let mut h = std::io::stderr().lock();
            let _w = writeln!(h, "error: filesystem init failed: {err}");
            return ExitCode::from(2);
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
