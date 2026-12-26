use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::open;
use crate::Broken;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "arc_drawing_open_{}_{}_{}",
        std::process::id(),
        id,
        name
    ));
    fs::write(&path, bytes).unwrap();
    path
}

fn unread_why(path: &Path) -> String {
    let err = open(path).unwrap_err();
    match err {
        Broken::Unread { why, .. } => why,
        other => panic!("expected Broken::Unread, got {other:?}"),
    }
}

#[test]
fn detects_pdf_renamed_as_dwg() {
    let path = temp_file("misnamed.dwg", b"%PDF-1.7\r\n%\xa1\xb3\xc5\xd7\r\n");
    let why = unread_why(&path);
    fs::remove_file(&path).unwrap();
    assert!(why.contains("PDF"), "{why}");
    assert!(why.contains(".dwg"), "{why}");
}

#[test]
fn detects_zip_html_png_empty_and_dxf_renamed_as_dwg() {
    let cases: [(&str, &[u8], &str); 5] = [
        ("zip.dwg", b"PK\x03\x04\x14\x00\x00\x00", "ZIP"),
        ("html.dwg", b"  <!DOCTYPE html><html>", "HTML"),
        ("png.dwg", b"\x89PNG\r\n\x1a\n\x00\x00", "PNG"),
        ("empty.dwg", b"", "empty"),
        ("dxf.dwg", b"  0\r\nSECTION\r\n2\r\nHEADER\r\n", "DXF"),
    ];
    for (name, bytes, needle) in cases {
        let path = temp_file(name, bytes);
        let why = unread_why(&path);
        fs::remove_file(&path).unwrap();
        assert!(why.contains(needle), "{name}: {why}");
    }
}

#[test]
fn detects_dwg_renamed_as_dxf_and_unsupported_dwg_version() {
    let dwg_as_dxf = temp_file("binary.dxf", b"AC1032\x00\x00\x00\x00\x00\x00");
    let why = unread_why(&dwg_as_dxf);
    fs::remove_file(&dwg_as_dxf).unwrap();
    assert!(why.contains("DWG") && why.contains("AC1032"), "{why}");

    let old_dwg = temp_file("ancient.dwg", b"AC1006\x00\x00\x00\x00\x00\x00");
    let why = unread_why(&old_dwg);
    fs::remove_file(&old_dwg).unwrap();
    assert!(why.contains("AC1006"), "{why}");

    let garbage = temp_file("garbage.dwg", b"\x01\x02\x03\x04ABCD");
    let why = unread_why(&garbage);
    fs::remove_file(&garbage).unwrap();
    assert!(why.contains("not a valid DWG header"), "{why}");
}
