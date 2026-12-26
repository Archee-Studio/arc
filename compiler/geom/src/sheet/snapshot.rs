use std::convert::Infallible;
use std::fmt::Display;
use std::io::Read as _;

use rkyv::rancor::Error as RkyvError;
use rkyv::util::AlignedVec;
use ruzstd::decoding::StreamingDecoder;
use ruzstd::encoding::{CompressionLevel, compress_to_vec};

use super::Sheet;

const MAGIC: [u8; 4] = *b"ARSH";
const VERSION: u8 = 7;
const HEADER: usize = 13;
const MOST_BYTES: u64 = 512 * 1024 * 1024;
const EXPECTED_RATIO: usize = 8;
const MOST_WINDOW: u64 = 32 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("not a sheet snapshot")]
    NotSnapshot,
    #[error("sheet snapshot version {0} is not readable here")]
    Version(u8),
    #[error("sheet snapshot is damaged: {0}")]
    Damaged(String),
}

pub fn fastest(raw: &[u8]) -> Result<Vec<u8>, Infallible> {
    Ok(compress_to_vec(raw, CompressionLevel::Fastest))
}

pub fn to_snapshot<E: Display>(
    sheet: &Sheet,
    pack: impl FnOnce(&[u8]) -> Result<Vec<u8>, E>,
) -> Result<Vec<u8>, SnapshotError> {
    let raw = rkyv::to_bytes::<RkyvError>(sheet)
        .map_err(|err| SnapshotError::Damaged(err.to_string()))?;
    if u64::try_from(raw.len()).unwrap_or(u64::MAX) > MOST_BYTES {
        return Err(SnapshotError::Damaged(format!(
            "{} bytes is more than a snapshot holds",
            raw.len()
        )));
    }
    let packed = pack(raw.as_slice()).map_err(|err| SnapshotError::Damaged(err.to_string()))?;
    let mut out = Vec::with_capacity(HEADER.saturating_add(packed.len()));
    out.extend_from_slice(&MAGIC);
    out.push(VERSION);
    out.extend_from_slice(&u64::try_from(raw.len()).unwrap_or(u64::MAX).to_le_bytes());
    out.extend_from_slice(&packed);
    Ok(out)
}

pub fn open_snapshot(bytes: &[u8]) -> Result<Sheet, SnapshotError> {
    if bytes.get(..MAGIC.len()) != Some(MAGIC.as_slice()) {
        return Err(SnapshotError::NotSnapshot);
    }
    match bytes.get(MAGIC.len()) {
        Some(&VERSION) => {}
        Some(other) => return Err(SnapshotError::Version(*other)),
        None => return Err(SnapshotError::NotSnapshot),
    }
    let size = bytes
        .get(MAGIC.len() + 1..HEADER)
        .and_then(|size| <[u8; 8]>::try_from(size).ok())
        .map(u64::from_le_bytes)
        .ok_or(SnapshotError::NotSnapshot)?;
    if size > MOST_BYTES {
        return Err(SnapshotError::Damaged(format!(
            "{size} bytes unpacked is too many"
        )));
    }
    let packed = bytes.get(HEADER..).unwrap_or_default();
    let mut decoder = StreamingDecoder::new_with_max_window_size(packed, MOST_WINDOW)
        .map_err(|err| SnapshotError::Damaged(err.to_string()))?;
    let guess = packed.len().saturating_mul(EXPECTED_RATIO);
    let mut aligned =
        AlignedVec::<16>::with_capacity(usize::try_from(size).unwrap_or(0).min(guess));
    std::io::copy(&mut (&mut decoder).take(size), &mut aligned)
        .map_err(|err| SnapshotError::Damaged(err.to_string()))?;
    if u64::try_from(aligned.len()).ok() != Some(size) {
        return Err(SnapshotError::Damaged("the snapshot ends early".to_owned()));
    }
    let mut more = [0_u8; 1];
    let extra = decoder
        .read(&mut more)
        .map_err(|err| SnapshotError::Damaged(err.to_string()))?;
    if extra > 0 || !decoder.get_ref().is_empty() {
        return Err(SnapshotError::Damaged(
            "the snapshot holds more than its header says".to_owned(),
        ));
    }
    rkyv::from_bytes::<Sheet, RkyvError>(&aligned)
        .map_err(|err| SnapshotError::Damaged(err.to_string()))
}

#[cfg(test)]
#[path = "snapshot.test.rs"]
mod tests;
