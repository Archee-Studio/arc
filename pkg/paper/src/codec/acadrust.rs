mod decode;
pub(crate) mod ops;
mod sig;

use std::fs;
use std::path::Path;

use crate::codec::{
    CadCodec, DrawingAudit, DrawingDiff, DrawingFormat, DrawingParity, dxf, print, svg, werr,
};
use crate::error::PaperError;
use crate::ink::paper::Sheet;

const BUILTIN_VERSION: &str = "builtin (acadrust 0.6.9)";

#[derive(Clone, Copy, Debug, Default)]
pub struct AcadrustCodec;

impl AcadrustCodec {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl CadCodec for AcadrustCodec {
    fn name(&self) -> &str {
        "builtin"
    }

    fn available(&self) -> bool {
        true
    }

    fn version(&self) -> Result<String, PaperError> {
        Ok(BUILTIN_VERSION.to_owned())
    }

    fn encode(&self, sheet: &Sheet, format: DrawingFormat) -> Result<Vec<u8>, PaperError> {
        if format == DrawingFormat::Dxf {
            return dxf::dxf(sheet).map_err(PaperError::Write);
        }
        if format.is_dwg() {
            let version = format.acadrust_version().ok_or_else(|| {
                werr(format!(
                    "builtin unsupported `{}`; use `--drawing-backend cadaver`",
                    format.cadaver_format()
                ))
            })?;
            return dxf::dwg(sheet, version).map_err(PaperError::Write);
        }
        let raw = dxf::dxf(sheet).map_err(PaperError::Write)?;
        self.transcode_dxf_bytes(&raw, format)
    }

    fn decode(&self, bytes: &[u8]) -> Result<Sheet, PaperError> {
        let doc = ops::read_doc_bytes(bytes)?;
        Ok(decode::doc_to_sheet(&doc))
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

    fn convert(
        &self,
        input: &Path,
        output: &Path,
        format: DrawingFormat,
    ) -> Result<String, PaperError> {
        let mut doc = ops::read_doc(input)?;
        let bytes = ops::write_doc_bytes(&mut doc, format)?;
        fs::write(output, &bytes)
            .map_err(|e| werr(format!("write `{}`: {e}", output.display())))?;
        Ok(format!(
            "builtin converted `{}` -> `{}` ({}, {} bytes)",
            input.display(),
            output.display(),
            format.cadaver_format(),
            bytes.len()
        ))
    }

    fn transcode_dxf_bytes(
        &self,
        dxf_bytes: &[u8],
        format: DrawingFormat,
    ) -> Result<Vec<u8>, PaperError> {
        let mut doc = ops::read_doc_bytes(dxf_bytes)?;
        ops::write_doc_bytes(&mut doc, format)
    }

    fn parity(&self, drawing: &Path) -> Result<DrawingParity, PaperError> {
        ops::parity(drawing)
    }

    fn audit(&self, drawing: &Path) -> Result<DrawingAudit, PaperError> {
        ops::audit(drawing)
    }

    fn diff(&self, a: &Path, b: &Path) -> Result<DrawingDiff, PaperError> {
        ops::diff(a, b)
    }

    fn render_png(&self, _: &Path, _: &Path, _: u32, _: u32) -> Result<String, PaperError> {
        Err(werr(
            "builtin engine does not render PNG from arbitrary CAD files; use `--drawing-backend cadaver` or `Drawing::png()`",
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::AcadrustCodec;
    use crate::codec::{CadCodec, DrawingBackend, DrawingFormat, resolve_backend, select_codec, werr};
    use crate::error::PaperError;
    use crate::ink::flat::{Ink, P2, Path2, Stroke};
    use crate::ink::paper::{Anchor, Item, Sheet, Words};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Result<Self, PaperError> {
            let dir = std::env::temp_dir().join(format!(
                "arc-codec-{}-{}",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).map_err(|e| werr(e.to_string()))?;
            Ok(Self(dir))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _rm = fs::remove_dir_all(&self.0);
        }
    }

    fn sample_sheet(x0: f64) -> Sheet {
        let mut s = Sheet::blank(1.0);
        s.items.push(Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(x0, 80.0), P2::new(125.0, 80.0)),
        }));
        s.items.push(Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Arc {
                center: P2::new(100.0, 80.0),
                radius: 18.0,
                from: 0.0,
                sweep: std::f64::consts::TAU,
            },
        }));
        s.items.push(Item::Words(Words {
            at: P2::new(42.0, 24.0),
            text: "BRACKET-01".to_owned(),
            height: 4.0,
            turn: 0.0,
            anchor: Anchor::Left,
            ink: Ink::Text,
        }));
        s
    }

    #[test]
    fn parse_backend_kinds() -> Result<(), PaperError> {
        if DrawingBackend::parse("acadrust")? != DrawingBackend::Builtin
            || DrawingBackend::parse("rust")? != DrawingBackend::Builtin
            || DrawingBackend::parse("builtin")? != DrawingBackend::Builtin
            || DrawingBackend::parse("cadaver")? != DrawingBackend::Cadaver
            || DrawingBackend::parse("auto")? != DrawingBackend::Auto
            || DrawingBackend::parse("")? != DrawingBackend::Auto
            || DrawingBackend::parse("unknown").is_ok()
        {
            return Err(werr("backend parse mismatch"));
        }
        Ok(())
    }

    #[test]
    fn builtin_encode_decode_audit_and_diff() -> Result<(), PaperError> {
        let codec = AcadrustCodec::new();
        let sheet = sample_sheet(75.0);
        let dwg = codec.encode(&sheet, DrawingFormat::DwgR2018)?;
        if dwg.get(..6) != Some(b"AC1032".as_slice()) {
            return Err(werr("expected AC1032 header"));
        }
        let decoded = codec.decode(&dwg)?;
        if decoded.items.len() < 3 {
            return Err(werr("expected decoded items"));
        }
        let dir = Scratch::new()?;
        let dwg_p = dir.0.join("native.dwg");
        let dxf_p = dir.0.join("converted.dxf");
        let moved_p = dir.0.join("moved.dwg");
        fs::write(&dwg_p, &dwg).map_err(|e| werr(e.to_string()))?;
        let audit = codec.audit(&dwg_p)?;
        if !audit.passed || audit.errors != 0 {
            return Err(werr(format!("audit failed: {audit:?}")));
        }
        let parity = codec.parity(&dwg_p)?;
        if parity.version.as_deref() != Some("AC1032") || parity.entity_count.unwrap_or(0) < 3 {
            return Err(werr(format!("unexpected parity: {parity:?}")));
        }
        let _msg = codec.convert(&dwg_p, &dxf_p, DrawingFormat::Dxf)?;
        let diff = codec.diff(&dwg_p, &dxf_p)?;
        if !diff.identical {
            return Err(werr(format!("DWG<->DXF diff mismatch: {diff:?}")));
        }
        let moved = codec.encode(&sample_sheet(76.0), DrawingFormat::DwgR2018)?;
        fs::write(&moved_p, moved).map_err(|e| werr(e.to_string()))?;
        if codec.diff(&dwg_p, &moved_p)?.identical {
            return Err(werr("diff missed moved line coordinate"));
        }
        let resolved = resolve_backend(DrawingBackend::Auto);
        if select_codec(DrawingBackend::Auto)?.name() != resolved.as_str() {
            return Err(werr("auto resolution mismatch"));
        }
        Ok(())
    }
}
