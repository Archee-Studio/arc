use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::engine::{DrawingAudit, DrawingDiff, DrawingEngine, DrawingFormat, DrawingParity};
use crate::error::PaperError;

const DEFAULT_BREW_BIN: &str = "/opt/homebrew/bin/cadaver";

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct CadaverEngine {
    bin: PathBuf,
}

fn io_err(ctx: &str, err: std::io::Error) -> PaperError {
    PaperError::Write(format!("{ctx}: {err}"))
}

struct TempDir(PathBuf);

impl TempDir {
    fn create() -> Result<Self, PaperError> {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("arc-cadaver-{}-{seq}", std::process::id()));
        fs::create_dir_all(&dir).map_err(|e| io_err("temp dir", e))?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

impl CadaverEngine {
    #[must_use]
    pub fn detect() -> Self {
        if let Some(env_bin) = std::env::var_os("CADAVER_BIN")
            && !env_bin.is_empty()
        {
            return Self { bin: PathBuf::from(env_bin) };
        }
        let exe = format!("cadaver{}", std::env::consts::EXE_SUFFIX);
        if let Some(path_var) = std::env::var_os("PATH")
            && let Some(found) = std::env::split_paths(&path_var).map(|d| d.join(&exe)).find(|p| p.is_file())
        {
            return Self { bin: found };
        }
        let brew = PathBuf::from(DEFAULT_BREW_BIN);
        Self { bin: if brew.is_file() { brew } else { PathBuf::from(exe) } }
    }

    #[must_use]
    pub fn with_bin(bin: PathBuf) -> Self {
        Self { bin }
    }

    pub fn transcode_bytes(&self, dxf_bytes: &[u8], format: DrawingFormat) -> Result<Vec<u8>, PaperError> {
        let dir = TempDir::create()?;
        let in_path = dir.path().join("input.dxf");
        let out_path = dir.path().join(format!("output.{}", format.extension()));
        fs::write(&in_path, dxf_bytes).map_err(|e| io_err("write dxf", e))?;
        let _out = self.convert(&in_path, &out_path, format)?;
        fs::read(&out_path).map_err(|e| io_err("read drawing", e))
    }

    #[expect(clippy::too_many_arguments, reason = "cadaver query CLI args")]
    pub fn query_window(
        &self,
        drawing: &Path,
        min_x: f64,
        min_y: f64,
        max_x: f64,
        max_y: f64,
        kind: Option<&str>,
        layer: Option<&str>,
    ) -> Result<String, PaperError> {
        let coords = [min_x, min_y, max_x, max_y].map(|v| OsString::from(v.to_string()));
        let mut args: Vec<&OsStr> = vec![OsStr::new("query"), drawing.as_os_str()];
        args.extend(coords.iter().map(OsString::as_os_str));
        if let Some(k) = kind {
            args.extend([OsStr::new("--kind"), OsStr::new(k)]);
        }
        if let Some(l) = layer {
            args.extend([OsStr::new("--layer"), OsStr::new(l)]);
        }
        self.run(&args)
    }

    pub fn recover(&self, input: &Path, output: &Path, format: Option<DrawingFormat>) -> Result<String, PaperError> {
        let mut args = vec![OsStr::new("recover"), input.as_os_str(), output.as_os_str()];
        if let Some(fmt) = format {
            args.push(OsStr::new(fmt.as_cli_arg()));
        }
        self.run(&args)
    }

    fn run(&self, args: &[&OsStr]) -> Result<String, PaperError> {
        let raw_bin = self.bin.as_os_str();
        if raw_bin.is_empty() || raw_bin.as_encoded_bytes().contains(&0) {
            return Err(PaperError::Write("invalid cadaver binary path".to_owned()));
        }
        let output = Command::new(&self.bin).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).output().map_err(|e| {
            if e.kind() == ErrorKind::NotFound {
                PaperError::Write(format!("cadaver `{}` not available", self.bin.display()))
            } else {
                io_err("run cadaver", e)
            }
        })?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = if stderr.trim().is_empty() { stdout.trim() } else { stderr.trim() };
            let code = output.status.code().map_or_else(|| "signal".to_owned(), |c| c.to_string());
            return Err(PaperError::Write(format!("cadaver exited with {code}: {detail}")));
        }
        Ok(stdout)
    }
}

impl DrawingEngine for CadaverEngine {
    fn name(&self) -> &str { "cadaver" }
    fn available(&self) -> bool { self.version().is_ok() }
    fn version(&self) -> Result<String, PaperError> {
        Ok(self.run(&[OsStr::new("--version")])?.trim().to_owned())
    }
    fn convert(&self, input: &Path, output: &Path, format: DrawingFormat) -> Result<String, PaperError> {
        self.run(&[OsStr::new("convert"), input.as_os_str(), output.as_os_str(), OsStr::new(format.as_cli_arg())])
    }
    fn transcode_dxf_bytes(&self, dxf_bytes: &[u8], format: DrawingFormat) -> Result<Vec<u8>, PaperError> {
        self.transcode_bytes(dxf_bytes, format)
    }
    fn parity(&self, drawing: &Path) -> Result<DrawingParity, PaperError> {
        Ok(parse_parity(&self.run(&[OsStr::new("parity"), drawing.as_os_str()])?))
    }
    fn audit(&self, drawing: &Path) -> Result<DrawingAudit, PaperError> {
        Ok(parse_audit(&self.run(&[OsStr::new("audit"), drawing.as_os_str()])?))
    }
    fn diff(&self, a: &Path, b: &Path) -> Result<DrawingDiff, PaperError> {
        Ok(parse_diff(&self.run(&[OsStr::new("diff"), a.as_os_str(), b.as_os_str()])?))
    }
    fn render_png(&self, drawing: &Path, output: &Path, width: u32, height: u32) -> Result<String, PaperError> {
        let (w, h) = (width.to_string(), height.to_string());
        self.run(&[OsStr::new("render-png"), drawing.as_os_str(), output.as_os_str(), OsStr::new(&w), OsStr::new(&h)])
    }
}

fn parse_parity(raw_json: &str) -> DrawingParity {
    DrawingParity {
        version: json_str(raw_json, "version"),
        entity_count: json_u64(raw_json, "entity_count"),
        layer_count: json_u64(raw_json, "layer_count"),
        raw_json: raw_json.to_owned(),
    }
}

fn parse_audit(raw_output: &str) -> DrawingAudit {
    let je = json_u64(raw_output, "errors");
    let jw = json_u64(raw_output, "warnings");
    let (errors, warnings, passed) = if je.is_some() || jw.is_some() {
        let e = je.unwrap_or(0);
        (e, jw.unwrap_or(0), json_bool(raw_output, "clean").unwrap_or(e == 0))
    } else if let Some(e) = parse_text_count(raw_output, "error") {
        (e, parse_text_count(raw_output, "warning").unwrap_or(0), e == 0)
    } else {
        let t = raw_output.trim();
        let explicit_clean = t.eq_ignore_ascii_case("clean")
            || t.eq_ignore_ascii_case("ok")
            || t.eq_ignore_ascii_case("no errors");
        let e = u64::from(!explicit_clean);
        (e, parse_text_count(raw_output, "warning").unwrap_or(0), explicit_clean)
    };
    DrawingAudit { raw_output: raw_output.to_owned(), errors, warnings, passed }
}

fn parse_diff(raw_output: &str) -> DrawingDiff {
    let identical = match (json_u64(raw_output, "added"), json_u64(raw_output, "removed"), json_u64(raw_output, "modified")) {
        (Some(a), Some(r), Some(m)) => a == 0 && r == 0 && m == 0,
        _ => {
            let t = raw_output.trim();
            t.is_empty() || t.eq_ignore_ascii_case("identical") || t.eq_ignore_ascii_case("no differences")
        }
    };
    DrawingDiff { raw_output: raw_output.to_owned(), identical }
}

fn parse_text_count(text: &str, stem: &str) -> Option<u64> {
    let plural = format!("{stem}s");
    for seg in text.split([',', ';', '\n']) {
        let (mut labeled, mut num) = (false, None);
        for tok in seg.split(|ch: char| !ch.is_ascii_alphanumeric()) {
            if tok.eq_ignore_ascii_case(stem) || tok.eq_ignore_ascii_case(&plural) {
                labeled = true;
            } else if num.is_none()
                && let Ok(v) = tok.parse::<u64>()
            {
                num = Some(v);
            }
        }
        if labeled && num.is_some() {
            return num;
        }
    }
    None
}

fn json_read_string(input: &str) -> Option<(String, &str)> {
    let rest = input.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.char_indices();
    while let Some((idx, ch)) = chars.next() {
        match ch {
            '"' => return Some((out, rest.get(idx.checked_add(1)?..)?)),
            '\\' => {
                let (_, esc) = chars.next()?;
                out.push(match esc { 'n' => '\n', 'r' => '\r', 't' => '\t', other => other });
            }
            other => out.push(other),
        }
    }
    None
}

fn json_top_value<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let mut rest = json.trim_start();
    if !rest.starts_with('{') {
        return None;
    }
    let (mut depth, mut expect_key) = (0_usize, false);
    while let Some(ch) = rest.chars().next() {
        match ch {
            '{' | '[' => {
                depth = depth.checked_add(1)?;
                expect_key = ch == '{' && depth == 1;
                rest = rest.get(1..)?;
            }
            '}' | ']' => {
                depth = depth.checked_sub(1)?;
                expect_key = false;
                rest = rest.get(1..)?;
            }
            ',' => {
                expect_key = depth == 1;
                rest = rest.get(1..)?;
            }
            '"' => {
                let (text, after) = json_read_string(rest)?;
                if depth == 1 && expect_key {
                    let val = after.trim_start().strip_prefix(':')?.trim_start();
                    if text == key {
                        return Some(val);
                    }
                    expect_key = false;
                    rest = val;
                } else {
                    rest = after;
                }
            }
            c if c.is_whitespace() => rest = rest.trim_start(),
            _ => {
                expect_key = false;
                rest = rest.get(ch.len_utf8()..)?;
            }
        }
    }
    None
}

fn check_delim(tail: &str) -> Option<()> {
    match tail.chars().next() {
        Some(ch) if !ch.is_whitespace() && !matches!(ch, ',' | '}' | ']') => None,
        _ => Some(()),
    }
}

fn json_str(json: &str, key: &str) -> Option<String> {
    Some(json_read_string(json_top_value(json, key)?)?.0)
}

fn json_u64(json: &str, key: &str) -> Option<u64> {
    let value = json_top_value(json, key)?;
    let len = value.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(value.len());
    if len == 0 {
        return None;
    }
    check_delim(value.get(len..)?)?;
    value.get(..len)?.parse::<u64>().ok()
}

fn json_bool(json: &str, key: &str) -> Option<bool> {
    let value = json_top_value(json, key)?;
    let (flag, tail) = value
        .strip_prefix("true")
        .map(|r| (true, r))
        .or_else(|| value.strip_prefix("false").map(|r| (false, r)))?;
    check_delim(tail)?;
    Some(flag)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::flat::{Ink, P2, Path2, Stroke};
    use crate::ink::paper::{Item, Sheet};

    #[test]
    fn format_cli_args_and_extensions() {
        let cases = [
            (DrawingFormat::DwgR2000, "dwg-ac15", "dwg"),
            (DrawingFormat::DwgR2004, "dwg-ac18", "dwg"),
            (DrawingFormat::DwgR2007, "dwg-ac21", "dwg"),
            (DrawingFormat::DwgR2010, "dwg-ac24", "dwg"),
            (DrawingFormat::DwgR2013, "dwg-ac27", "dwg"),
            (DrawingFormat::DwgR2018, "dwg-ac32", "dwg"),
            (DrawingFormat::Dxf, "dxf", "dxf"),
            (DrawingFormat::DxfBinary, "dxf-binary", "dxf"),
            (DrawingFormat::DxfR12, "dxf-r12", "dxf"),
            (DrawingFormat::Glb, "glb", "glb"),
        ];
        for (fmt, arg, ext) in cases {
            assert_eq!(fmt.as_cli_arg(), arg);
            assert_eq!(fmt.extension(), ext);
        }
    }

    #[test]
    fn parse_parity_audit_and_diff_outputs() {
        let sample = r#"{"version":"AC1032","entity_count":14,"by_kind":{"LINE":10,"version":"ignored"},"layer_count":3}"#;
        let parity = parse_parity(sample);
        assert_eq!((parity.version.as_deref(), parity.entity_count, parity.layer_count), (Some("AC1032"), Some(14), Some(3)));
        let clean = parse_audit(r#"{"checked_entities":2,"errors":0,"warnings":1,"clean":true}"#);
        assert_eq!((clean.errors, clean.warnings, clean.passed), (0, 1, true));
        let failed = parse_audit("Audit complete: 2 errors, 1 warning");
        assert_eq!((failed.errors, failed.warnings, failed.passed), (2, 1, false));
        assert!(parse_diff(r#"{"added":0,"removed":0,"modified":0,"unchanged":5}"#).identical);
        assert!(!parse_diff(r#"{"added":1,"removed":0,"modified":0,"unchanged":4}"#).identical);
    }

    #[test]
    fn unavailable_binary_errors_gracefully() {
        let cli = CadaverEngine::with_bin(PathBuf::from("/nonexistent/cadaver-missing"));
        assert!(!cli.available());
        assert!(cli.version().is_err());
        assert!(cli.transcode_bytes(b"", DrawingFormat::DwgR2018).is_err());
    }

    #[test]
    fn live_dxf_to_dwg_roundtrip() -> Result<(), PaperError> {
        let cli = CadaverEngine::detect();
        if !cli.available() {
            return Ok(());
        }
        let mut sheet = Sheet::blank(1.0);
        sheet.items.push(Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(10.0, 10.0), P2::new(50.0, 10.0)),
        }));
        let dxf_bytes = crate::write::outfile::dxf(&sheet).map_err(PaperError::Write)?;
        let dwg_bytes = cli.transcode_bytes(&dxf_bytes, DrawingFormat::DwgR2018)?;
        if dwg_bytes.get(..6) != Some(b"AC1032".as_slice()) {
            return Err(PaperError::Write("expected AC1032 DWG header".to_owned()));
        }
        let dir = TempDir::create()?;
        let dwg_path = dir.path().join("roundtrip.dwg");
        fs::write(&dwg_path, &dwg_bytes).map_err(|e| io_err("write dwg", e))?;
        let audit = cli.audit(&dwg_path)?;
        if !audit.passed || audit.errors != 0 {
            return Err(PaperError::Write(format!("cadaver audit failed: {audit:?}")));
        }
        let parity = cli.parity(&dwg_path)?;
        if parity.version.as_deref() != Some("AC1032") || parity.entity_count.unwrap_or(0) < 1 {
            return Err(PaperError::Write(format!("unexpected parity: {parity:?}")));
        }
        Ok(())
    }
}
