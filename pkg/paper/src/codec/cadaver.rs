#[cfg(feature = "cadaver")]
mod link;
#[cfg(feature = "cadaver")]
pub use link::{Draft, Session};
mod parse;
pub(crate) mod read;

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::codec::{CadCodec, DrawingAudit, DrawingDiff, DrawingParity, Release, dxf, print, svg};
use crate::error::PaperError;
use crate::ink::paper::Sheet;

const DEFAULT_BREW_BIN: &str = "/opt/homebrew/bin/cadaver";

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct CadaverCodec {
    bin: Option<PathBuf>,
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

impl CadaverCodec {
    #[cfg(feature = "cadaver")]
    #[must_use]
    pub const fn linked() -> Self {
        Self { bin: None }
    }

    #[must_use]
    pub fn detect() -> Option<Self> {
        if let Some(env_bin) = std::env::var_os("CADAVER_BIN")
            && !env_bin.is_empty()
        {
            let path = PathBuf::from(env_bin);
            return path.is_file().then_some(Self { bin: Some(path) });
        }
        if cfg!(feature = "cadaver") {
            return Some(Self { bin: None });
        }
        let exe = format!("cadaver{}", std::env::consts::EXE_SUFFIX);
        if let Some(path_var) = std::env::var_os("PATH")
            && let Some(found) = std::env::split_paths(&path_var)
                .map(|d| d.join(&exe))
                .find(|p| p.is_file())
        {
            return Some(Self { bin: Some(found) });
        }
        let brew = PathBuf::from(DEFAULT_BREW_BIN);
        brew.is_file().then_some(Self { bin: Some(brew) })
    }

    #[must_use]
    pub fn with_bin(bin: PathBuf) -> Self {
        Self { bin: Some(bin) }
    }

    pub(crate) fn to_ascii_dxf(&self, bytes: &[u8]) -> Result<Vec<u8>, PaperError> {
        if read::is_ascii_dxf(bytes) {
            return Ok(bytes.to_vec());
        }
        #[cfg(feature = "cadaver")]
        if self.bin.is_none() {
            return link::to_ascii_dxf(bytes);
        }
        let ext = if bytes.get(..4) == Some(b"AC10".as_slice()) {
            "dwg"
        } else {
            "dxf"
        };
        let dir = TempDir::create()?;
        let in_path = dir.path().join(format!("input.{ext}"));
        let dxf_path = dir.path().join("decoded.dxf");
        fs::write(&in_path, bytes).map_err(|e| io_err("write input", e))?;
        let _out = self.convert(&in_path, &dxf_path, Release::DXF)?;
        fs::read(&dxf_path).map_err(|e| io_err("read dxf", e))
    }

    pub fn transcode_bytes(
        &self,
        dxf_bytes: &[u8],
        format: Release,
    ) -> Result<Vec<u8>, PaperError> {
        #[cfg(feature = "cadaver")]
        if self.bin.is_none() {
            return link::save(dxf_bytes, format);
        }
        let dir = TempDir::create()?;
        let in_path = dir.path().join("input.dxf");
        let out_path = dir.path().join(format!("output.{}", format.ending));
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
        #[cfg(feature = "cadaver")]
        if self.bin.is_none() {
            let hits = link::load(drawing)?.query([min_x, min_y], [max_x, max_y], kind, layer)?;
            return Ok(serde_json::json!({"hits": hits.len()}).to_string());
        }
        let window = OsString::from(format!("{min_x},{min_y},{max_x},{max_y}"));
        let mut args: Vec<&OsStr> = vec![
            OsStr::new("find"),
            drawing.as_os_str(),
            OsStr::new("--window"),
            window.as_os_str(),
        ];
        if let Some(k) = kind {
            args.extend([OsStr::new("--kind"), OsStr::new(k)]);
        }
        if let Some(l) = layer {
            args.extend([OsStr::new("--layer"), OsStr::new(l)]);
        }
        self.run(&args)
    }

    pub fn recover(
        &self,
        input: &Path,
        output: &Path,
        format: Option<Release>,
    ) -> Result<String, PaperError> {
        #[cfg(feature = "cadaver")]
        if self.bin.is_none() {
            return link::recover(input, output, format);
        }
        let mut args = vec![
            OsStr::new("build"),
            input.as_os_str(),
            OsStr::new("-o"),
            output.as_os_str(),
            OsStr::new("--with"),
            OsStr::new("recover"),
        ];
        if let Some(fmt) = format {
            args.extend([OsStr::new("--to"), OsStr::new(fmt.engine)]);
        }
        self.run(&args)
    }

    fn run(&self, args: &[&OsStr]) -> Result<String, PaperError> {
        self.run_allowing(args, &[0])
    }

    fn run_allowing(&self, args: &[&OsStr], allowed_codes: &[i32]) -> Result<String, PaperError> {
        let bin = self
            .bin
            .as_ref()
            .ok_or_else(|| PaperError::Write("missing CLI path".to_owned()))?;
        let raw_bin = bin.as_os_str();
        if raw_bin.is_empty() || raw_bin.as_encoded_bytes().contains(&0) {
            return Err(PaperError::Write("invalid cadaver binary path".to_owned()));
        }
        let output = Command::new(bin)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| {
                if e.kind() == ErrorKind::NotFound {
                    PaperError::Write(format!("cadaver `{}` not available", bin.display()))
                } else {
                    io_err("run cadaver", e)
                }
            })?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let allowed = output
            .status
            .code()
            .is_some_and(|code| allowed_codes.contains(&code));
        if !allowed {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = if stderr.trim().is_empty() {
                stdout.trim()
            } else {
                stderr.trim()
            };
            let code = output
                .status
                .code()
                .map_or_else(|| "signal".to_owned(), |c| c.to_string());
            return Err(PaperError::Write(format!(
                "cadaver exited with {code}: {detail}"
            )));
        }
        Ok(stdout)
    }
}

impl CadCodec for CadaverCodec {
    fn name(&self) -> &str {
        "cadaver"
    }

    fn available(&self) -> bool {
        self.version().is_ok()
    }

    fn version(&self) -> Result<String, PaperError> {
        #[cfg(feature = "cadaver")]
        if self.bin.is_none() {
            return link::version();
        }
        Ok(self.run(&[OsStr::new("--version")])?.trim().to_owned())
    }

    fn encode(&self, sheet: &Sheet, format: Release) -> Result<Vec<u8>, PaperError> {
        let raw = dxf::dxf(sheet).map_err(PaperError::Write)?;
        self.transcode_bytes(&raw, format)
    }

    fn decode(&self, bytes: &[u8]) -> Result<Sheet, PaperError> {
        let dxf_bytes = self.to_ascii_dxf(bytes)?;
        read::decode_dxf_sheet(&dxf_bytes)
    }

    fn encode_svg(&self, sheet: &Sheet) -> String {
        svg::svg(sheet)
    }

    fn encode_pdf(&self, sheet: &Sheet) -> Result<Vec<u8>, PaperError> {
        print::pdf(&[sheet]).map_err(PaperError::Write)
    }

    fn encode_png(&self, sheet: &Sheet) -> Result<Vec<u8>, PaperError> {
        print::png(sheet).map_err(PaperError::Write)
    }

    fn convert(&self, input: &Path, output: &Path, format: Release) -> Result<String, PaperError> {
        #[cfg(feature = "cadaver")]
        if self.bin.is_none() {
            return link::convert(input, output, format);
        }
        self.run(&[
            OsStr::new("build"),
            input.as_os_str(),
            OsStr::new("-o"),
            output.as_os_str(),
            OsStr::new("--to"),
            OsStr::new(format.engine),
        ])
    }

    fn transcode_dxf_bytes(
        &self,
        dxf_bytes: &[u8],
        format: Release,
    ) -> Result<Vec<u8>, PaperError> {
        self.transcode_bytes(dxf_bytes, format)
    }

    fn parity(&self, drawing: &Path) -> Result<DrawingParity, PaperError> {
        #[cfg(feature = "cadaver")]
        if self.bin.is_none() {
            return link::load(drawing)?.parity();
        }
        Ok(parse::parse_parity(
            &self.run(&[OsStr::new("show"), drawing.as_os_str()])?,
        ))
    }

    fn audit(&self, drawing: &Path) -> Result<DrawingAudit, PaperError> {
        #[cfg(feature = "cadaver")]
        if self.bin.is_none() {
            return link::load(drawing)?.audit();
        }
        Ok(parse::parse_audit(
            &self.run_allowing(&[OsStr::new("check"), drawing.as_os_str()], &[0, 1])?,
        ))
    }

    fn diff(&self, a: &Path, b: &Path) -> Result<DrawingDiff, PaperError> {
        #[cfg(feature = "cadaver")]
        if self.bin.is_none() {
            return link::load(a)?.diff(&link::load(b)?);
        }
        Ok(parse::parse_diff(&self.run_allowing(
            &[OsStr::new("diff"), a.as_os_str(), b.as_os_str()],
            &[0, 3],
        )?))
    }

    fn render_png(
        &self,
        drawing: &Path,
        output: &Path,
        width: u32,
        height: u32,
    ) -> Result<String, PaperError> {
        #[cfg(feature = "cadaver")]
        if self.bin.is_none() {
            return link::render(drawing, output, width, height);
        }
        let (w, h) = (width.to_string(), height.to_string());
        self.run(&[
            OsStr::new("build"),
            drawing.as_os_str(),
            OsStr::new("-o"),
            output.as_os_str(),
            OsStr::new("--to"),
            OsStr::new("png"),
            OsStr::new("--width"),
            OsStr::new(&w),
            OsStr::new("--height"),
            OsStr::new(&h),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::flat::{Ink, P2, Path2, Stroke};
    use crate::ink::paper::{Item, Sheet};

    #[test]
    fn unavailable_binary_errors_gracefully() {
        let cli = CadaverCodec::with_bin(PathBuf::from("/nonexistent/cadaver-missing"));
        assert!(!cli.available());
        assert!(cli.version().is_err());
        assert!(cli.transcode_bytes(b"", Release::DWG).is_err());
    }

    #[test]
    fn live_dxf_to_dwg_roundtrip() -> Result<(), PaperError> {
        let Some(cli) = CadaverCodec::detect() else {
            return Ok(());
        };
        if !cli.available() {
            return Ok(());
        }
        let mut sheet = Sheet::blank(1.0);
        sheet.items.push(Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(10.0, 10.0), P2::new(50.0, 10.0)),
        }));
        let dwg_bytes = cli.encode(&sheet, Release::DWG)?;
        if dwg_bytes.get(..6) != Some(b"AC1032".as_slice()) {
            return Err(PaperError::Write("expected AC1032 DWG header".to_owned()));
        }
        let dir = TempDir::create()?;
        let dwg_path = dir.path().join("roundtrip.dwg");
        fs::write(&dwg_path, &dwg_bytes).map_err(|e| io_err("write dwg", e))?;
        let audit = cli.audit(&dwg_path)?;
        if !audit.passed || audit.errors != 0 {
            return Err(PaperError::Write(format!(
                "cadaver audit failed: {audit:?}"
            )));
        }
        let parity = cli.parity(&dwg_path)?;
        if parity.version.as_deref() != Some("AC1032") || parity.entity_count.unwrap_or(0) < 1 {
            return Err(PaperError::Write(format!("unexpected parity: {parity:?}")));
        }
        let decoded = cli.decode(&dwg_bytes)?;
        if decoded.items.is_empty() {
            return Err(PaperError::Write("expected decoded items".to_owned()));
        }
        Ok(())
    }
}
