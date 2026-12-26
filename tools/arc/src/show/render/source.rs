use std::fmt::Write as _;
use std::path::Path;

use arc_design::Design;
use sha2::{Digest as _, Sha256};

const MARK: &str = "arc-source:";

fn plain(text: &str, out: &mut String) {
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"._-".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _written = write!(out, "%{byte:02X}");
        }
    }
}

pub(super) fn named(file: &str, design: &Design) -> Option<String> {
    let text = std::fs::read(file).ok()?;
    let name = Path::new(file).file_name()?.to_str()?;
    let mut out = MARK.to_owned();
    for byte in Sha256::digest(&text).into_iter().take(8) {
        let _written = write!(out, "{byte:02x}");
    }
    out.push(':');
    plain(name, &mut out);
    out.push(':');
    plain(&design.root.name, &mut out);
    out.push(';');
    Some(out)
}

pub(super) fn of(bytes: &[u8]) -> Option<String> {
    let bytes: Vec<u8> = bytes.iter().copied().filter(|byte| *byte != 0).collect();
    let mark = MARK.as_bytes();
    let start = bytes.windows(mark.len()).position(|part| part == mark)?;
    let rest = bytes.get(start..)?;
    let end = rest.iter().take(1024).position(|byte| *byte == b';')?;
    String::from_utf8(rest.get(..=end)?.to_vec()).ok()
}
