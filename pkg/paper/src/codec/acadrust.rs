use std::fs;
use std::path::Path;

use crate::codec::{
    CadCodec, CadaverCodec, DrawingAudit, DrawingDiff, DrawingParity, Release, cadaver, dxf, print,
    svg, werr,
};
use crate::error::PaperError;
use crate::ink::paper::Sheet;

const BUILTIN_VERSION: &str = "builtin (arc-dxf)";

fn require_cadaver(purpose: &str) -> Result<CadaverCodec, PaperError> {
    CadaverCodec::detect().ok_or_else(|| {
        werr(format!(
            "{purpose} requires cadaver (build with `--features cadaver` or install cadaver)"
        ))
    })
}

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

    fn encode(&self, sheet: &Sheet, format: Release) -> Result<Vec<u8>, PaperError> {
        let raw = dxf::dxf(sheet).map_err(PaperError::Write)?;
        if format == Release::DXF {
            return Ok(raw);
        }
        self.transcode_dxf_bytes(&raw, format)
    }

    fn decode(&self, bytes: &[u8]) -> Result<Sheet, PaperError> {
        if cadaver::read::is_ascii_dxf(bytes) {
            return cadaver::read::decode_dxf_sheet(bytes);
        }
        require_cadaver("decoding DWG or binary DXF")?.decode(bytes)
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
        format: Release,
    ) -> Result<String, PaperError> {
        let bytes = fs::read(input).map_err(|e| werr(format!("read `{}`: {e}", input.display())))?;
        if format == Release::DXF && cadaver::read::is_ascii_dxf(&bytes) {
            fs::write(output, &bytes)
                .map_err(|e| werr(format!("write `{}`: {e}", output.display())))?;
            return Ok(format!(
                "builtin converted `{}` -> `{}` ({}, {} bytes)",
                input.display(),
                output.display(),
                format.engine,
                bytes.len()
            ));
        }
        require_cadaver("converting drawing")?.convert(input, output, format)
    }

    fn transcode_dxf_bytes(
        &self,
        dxf_bytes: &[u8],
        format: Release,
    ) -> Result<Vec<u8>, PaperError> {
        if format == Release::DXF {
            return Ok(dxf_bytes.to_vec());
        }
        require_cadaver(&format!("encoding {}", format.engine))?
            .transcode_dxf_bytes(dxf_bytes, format)
    }

    fn parity(&self, drawing: &Path) -> Result<DrawingParity, PaperError> {
        require_cadaver("drawing parity")?.parity(drawing)
    }

    fn audit(&self, drawing: &Path) -> Result<DrawingAudit, PaperError> {
        require_cadaver("drawing audit")?.audit(drawing)
    }

    fn diff(&self, a: &Path, b: &Path) -> Result<DrawingDiff, PaperError> {
        require_cadaver("drawing diff")?.diff(a, b)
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
    use crate::codec::{
        CadCodec, CadaverCodec, DrawingBackend, Release, resolve_backend, select_codec, werr,
    };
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
    fn builtin_encode_decode_dxf_without_external_tools() -> Result<(), PaperError> {
        let codec = AcadrustCodec::new();
        let sheet = sample_sheet(75.0);
        let dxf = codec.encode(&sheet, Release::DXF)?;
        let decoded = codec.decode(&dxf)?;
        if decoded.items.len() < 3 {
            return Err(werr("expected decoded items"));
        }
        let resolved = resolve_backend(DrawingBackend::Auto);
        if select_codec(DrawingBackend::Auto)?.name() != resolved.as_str() {
            return Err(werr("auto resolution mismatch"));
        }
        Ok(())
    }

    #[test]
    fn builtin_encode_decode_audit_and_diff() -> Result<(), PaperError> {
        let Some(cadaver) = CadaverCodec::detect() else {
            return Ok(());
        };
        if !cadaver.available() {
            return Ok(());
        }
        let codec = AcadrustCodec::new();
        let sheet = sample_sheet(75.0);
        let dwg = codec.encode(&sheet, Release::DWG)?;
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
        let _msg = codec.convert(&dwg_p, &dxf_p, Release::DXF)?;
        let dxf_audit = codec.audit(&dxf_p)?;
        if !dxf_audit.passed || dxf_audit.errors != 0 {
            return Err(werr(format!("converted DXF audit failed: {dxf_audit:?}")));
        }
        let dxf_parity = codec.parity(&dxf_p)?;
        if dxf_parity.entity_count != parity.entity_count {
            return Err(werr(format!(
                "DWG<->DXF entity count mismatch: {parity:?} vs {dxf_parity:?}"
            )));
        }
        if !codec.diff(&dwg_p, &dwg_p)?.identical {
            return Err(werr("diff reported self mismatch"));
        }
        let diff = codec.diff(&dwg_p, &dxf_p)?;
        if !diff.raw_output.contains("\"added\":0,\"removed\":0") {
            return Err(werr(format!("DWG<->DXF diff mismatch: {diff:?}")));
        }
        let moved = codec.encode(&sample_sheet(76.0), Release::DWG)?;
        fs::write(&moved_p, moved).map_err(|e| werr(e.to_string()))?;
        if codec.diff(&dwg_p, &moved_p)?.identical {
            return Err(werr("diff missed moved line coordinate"));
        }
        Ok(())
    }
}
