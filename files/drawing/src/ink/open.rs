use std::fs::File;
use std::io::Read as _;
use std::path::Path;

use acadrust::io::dwg::DwgReadOptions;
use acadrust::io::dxf::DxfReaderConfiguration;
use acadrust::{CadDocument, DwgReader, DxfReader};

use super::pictured;
use crate::Broken;

const HEAD: usize = 64;

const SUPPORTED_DWG: [&str; 18] = [
    "AC1009", "AD1009", "AC1012", "AD1012", "AC1014", "AD1014", "AC1015", "AD1015", "AC1018",
    "AD1018", "AC1021", "AD1021", "AC1024", "AD1024", "AC1027", "AD1027", "AC1032", "AD1032",
];

fn read_head(path: &Path) -> Result<Vec<u8>, std::io::Error> {
    let mut file = File::open(path)?;
    let mut buf = [0u8; HEAD];
    let mut used = 0;
    while used < HEAD {
        let Some(slot) = buf.get_mut(used..) else {
            break;
        };
        let got = file.read(slot)?;
        if got == 0 {
            break;
        }
        used += got;
    }
    Ok(buf.get(..used).unwrap_or_default().to_vec())
}

fn trim_head(bytes: &[u8]) -> &[u8] {
    let mut rest = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    while let Some((first, tail)) = rest.split_first() {
        if first.is_ascii_whitespace() {
            rest = tail;
        } else {
            break;
        }
    }
    rest
}

fn starts_icase(bytes: &[u8], prefix: &[u8]) -> bool {
    bytes
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

fn sniff_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"%PDF-") {
        return Some("a PDF document (%PDF-)");
    }
    if bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"PK\x05\x06")
        || bytes.starts_with(b"PK\x07\x08")
    {
        return Some("a ZIP archive (PK header)");
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("a PNG image");
    }
    if bytes.starts_with(b"\xff\xd8\xff") {
        return Some("a JPEG image");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("a GIF image");
    }
    if bytes.starts_with(b"Rar!\x1a\x07") {
        return Some("a RAR archive");
    }
    if bytes.starts_with(b"7z\xbc\xaf\x27\x1c") {
        return Some("a 7-Zip archive");
    }
    if bytes.starts_with(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1") {
        return Some("an OLE compound file");
    }
    let trimmed = trim_head(bytes);
    if starts_icase(trimmed, b"<!doctype") || starts_icase(trimmed, b"<html") {
        return Some("an HTML document");
    }
    if starts_icase(trimmed, b"<?xml") || starts_icase(trimmed, b"<svg") {
        return Some("an XML/SVG document");
    }
    None
}

fn dwg_magic(bytes: &[u8]) -> Option<&str> {
    let head = bytes.get(..6)?;
    let valid = (head.starts_with(b"AC10") || head.starts_with(b"AD10"))
        && head
            .get(4..6)
            .is_some_and(|digits| digits.iter().all(u8::is_ascii_digit));
    if valid {
        std::str::from_utf8(head).ok()
    } else {
        None
    }
}

fn looks_like_dxf(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return true;
    }
    let trimmed = trim_head(bytes);
    let after_zero = trimmed
        .strip_prefix(b"0\r\n")
        .or_else(|| trimmed.strip_prefix(b"0\n"));
    if let Some(rest) = after_zero {
        let rest = trim_head(rest);
        if starts_icase(rest, b"SECTION") {
            return true;
        }
    }
    trimmed.starts_with(b"999\r\n") || trimmed.starts_with(b"999\n")
}

fn preview(bytes: &[u8]) -> String {
    let shown = bytes.get(..bytes.len().min(8)).unwrap_or(bytes);
    let parts: Vec<String> = shown
        .iter()
        .map(|byte| {
            if (0x20..=0x7E).contains(byte) {
                char::from(*byte).to_string()
            } else {
                format!("\\x{byte:02X}")
            }
        })
        .collect();
    format!("\"{}\"", parts.join(""))
}

fn unread(path: &Path, why: String) -> Broken {
    Broken::Unread {
        path: path.to_path_buf(),
        why,
    }
}

fn read_dwg(path: &Path, head: &[u8]) -> Result<CadDocument, Broken> {
    if let Some(kind) = sniff_kind(head) {
        return Err(unread(
            path,
            format!("file is {kind}, not a DWG drawing (wrong .dwg extension)"),
        ));
    }
    if looks_like_dxf(head) {
        return Err(unread(
            path,
            "file is a DXF drawing, not a binary DWG (wrong .dwg extension)".to_owned(),
        ));
    }
    match dwg_magic(head) {
        Some(version) if !SUPPORTED_DWG.contains(&version) => {
            return Err(unread(path, format!("unsupported DWG version {version}")));
        }
        None => {
            return Err(unread(
                path,
                format!("not a valid DWG header (starts with {})", preview(head)),
            ));
        }
        Some(_) => {}
    }
    let strict = DwgReader::from_file(path).and_then(|mut reader| reader.read());
    let mut doc = match strict {
        Ok(doc) => doc,
        Err(first) => {
            let recovered = DwgReader::from_file_with_options(path, DwgReadOptions::failsafe())
                .and_then(|mut reader| reader.read());
            match recovered {
                Ok(doc) => doc,
                Err(second) => {
                    return Err(unread(
                        path,
                        format!("{first} (failsafe recovery failed: {second})"),
                    ));
                }
            }
        }
    };
    pictured(&mut doc);
    Ok(doc)
}

fn read_dxf(path: &Path, head: &[u8]) -> Result<CadDocument, Broken> {
    if let Some(kind) = sniff_kind(head) {
        return Err(unread(
            path,
            format!("file is {kind}, not a DXF drawing (wrong extension)"),
        ));
    }
    if let Some(version) = dwg_magic(head) {
        return Err(unread(
            path,
            format!("file is a binary DWG ({version}), not a DXF drawing (wrong extension)"),
        ));
    }
    let strict = DxfReader::from_file(path).and_then(DxfReader::read);
    match strict {
        Ok(doc) => Ok(doc),
        Err(first) => {
            let config = DxfReaderConfiguration {
                failsafe: true,
                default_encoding: None,
            };
            let recovered = DxfReader::from_file(path)
                .map(|reader| reader.with_configuration(config))
                .and_then(DxfReader::read);
            match recovered {
                Ok(doc) => Ok(doc),
                Err(second) => Err(unread(
                    path,
                    format!("{first} (failsafe recovery failed: {second})"),
                )),
            }
        }
    }
}

pub(crate) fn open(path: &Path) -> Result<CadDocument, Broken> {
    let head = read_head(path).map_err(|err| unread(path, err.to_string()))?;
    if head.is_empty() {
        return Err(unread(path, "file is empty".to_owned()));
    }
    let ending = path.extension().unwrap_or_default().to_ascii_lowercase();
    if ending == "dwg" {
        read_dwg(path, &head)
    } else {
        read_dxf(path, &head)
    }
}

#[cfg(test)]
#[path = "open.test.rs"]
mod tests;
