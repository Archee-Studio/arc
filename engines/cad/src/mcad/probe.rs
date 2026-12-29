use arc_sys::fs::Fs;

use crate::mcad::error::StepError;
use crate::mcad::num::parse_finite_f64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CadFormat {
    Step,
    Iges,
    Ply,
    Xyz,
    ThreeMf,
    Unknown,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FormatProbe;

impl FormatProbe {
    #[must_use]
    pub fn from_extension(path: &str) -> CadFormat {
        let file_name = path.rsplit('/').next().unwrap_or(path);
        let Some((_stem, ext)) = file_name.rsplit_once('.') else {
            return CadFormat::Unknown;
        };
        match ext.to_ascii_lowercase().as_str() {
            "step" | "stp" => CadFormat::Step,
            "igs" | "iges" => CadFormat::Iges,
            "ply" => CadFormat::Ply,
            "xyz" => CadFormat::Xyz,
            "3mf" => CadFormat::ThreeMf,
            _ => CadFormat::Unknown,
        }
    }

    #[must_use]
    pub fn from_content(bytes: &[u8]) -> CadFormat {
        let Ok(text) = std::str::from_utf8(bytes) else {
            return CadFormat::Unknown;
        };
        let trimmed = text.trim_start();
        if trimmed.starts_with("ISO-10303-21;") {
            return CadFormat::Step;
        }
        if trimmed.starts_with("ply\n") || trimmed.starts_with("ply\r\n") {
            return CadFormat::Ply;
        }
        if trimmed.contains("<model") && trimmed.contains("3dmanufacturing") {
            return CadFormat::ThreeMf;
        }
        if let Some(first_line) = text.lines().next() {
            let line = first_line.strip_suffix('\r').unwrap_or(first_line);
            if line.len() == 80 && line.is_ascii() {
                let sec = line.as_bytes().get(72).copied();
                if matches!(sec, Some(b'S' | b'G' | b'D' | b'P' | b'T')) {
                    return CadFormat::Iges;
                }
            }
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() == 3
                && parse_finite_f64(cols.first().copied().unwrap_or(""), "probe.x").is_ok()
                && parse_finite_f64(cols.get(1).copied().unwrap_or(""), "probe.y").is_ok()
                && parse_finite_f64(cols.get(2).copied().unwrap_or(""), "probe.z").is_ok()
            {
                return CadFormat::Xyz;
            }
        }
        CadFormat::Unknown
    }

    #[must_use]
    pub fn detect(path: &str, bytes: &[u8]) -> CadFormat {
        let by_content = Self::from_content(bytes);
        if by_content != CadFormat::Unknown {
            by_content
        } else {
            Self::from_extension(path)
        }
    }
}

pub fn write_text_artifact<F: Fs>(
    fs: &mut F,
    path: &str,
    content: &str,
) -> Result<CadFormat, StepError> {
    let bytes = content.as_bytes();
    fs.write_atomic(path, bytes)?;
    Ok(FormatProbe::detect(path, bytes))
}

pub fn read_and_probe<F: Fs>(fs: &F, path: &str) -> Result<(CadFormat, String), StepError> {
    let bytes = fs.read(path)?;
    let fmt = FormatProbe::detect(path, &bytes);
    let text = String::from_utf8(bytes).map_err(|err| {
        let _ = err;
        StepError::InvalidUtf8
    })?;
    Ok((fmt, text))
}
