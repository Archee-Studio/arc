use std::io::{BufRead, Read, Write};

use crate::lsp::error::FrameError;

const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedFrame {
    pub payload: String,
    pub consumed: usize,
}

pub fn encode_frame(payload: &str) -> Vec<u8> {
    let header = format!("Content-Length: {}\r\n\r\n", payload.len());
    let mut out = Vec::with_capacity(header.len().saturating_add(payload.len()));
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(payload.as_bytes());
    out
}

pub fn decode_frame(buf: &[u8]) -> Result<DecodedFrame, FrameError> {
    let header_end = find_header_end(buf).ok_or(FrameError::IncompleteHeader)?;
    let header_bytes = buf.get(..header_end).unwrap_or(&[]);
    let content_len = parse_headers(header_bytes)?;
    let body_start = header_end.saturating_add(4);
    let available = buf.len().saturating_sub(body_start);
    if available < content_len {
        return Err(FrameError::IncompleteBody {
            expected: content_len,
            available,
        });
    }
    let body_end = body_start.saturating_add(content_len);
    let body = buf.get(body_start..body_end).unwrap_or(&[]);
    let payload = std::str::from_utf8(body)
        .map_err(|err| FrameError::InvalidUtf8 {
            detail: err.to_string(),
        })?
        .to_owned();
    Ok(DecodedFrame {
        payload,
        consumed: body_end,
    })
}

pub fn write_frame<W: Write>(writer: &mut W, payload: &str) -> Result<(), FrameError> {
    let bytes = encode_frame(payload);
    writer.write_all(&bytes).map_err(|err| FrameError::Io {
        detail: err.to_string(),
    })?;
    writer.flush().map_err(|err| FrameError::Io {
        detail: err.to_string(),
    })
}

pub fn read_frame<R: BufRead>(reader: &mut R) -> Result<Option<String>, FrameError> {
    let mut header_buf = Vec::new();
    let mut line = Vec::new();
    loop {
        let remaining = MAX_HEADER_BYTES.saturating_sub(header_buf.len());
        let n = read_header_line_bounded(reader, &mut line, remaining)?;
        if n == 0 {
            if header_buf.is_empty() {
                return Ok(None);
            }
            return Err(FrameError::IncompleteHeader);
        }
        if line == b"\r\n" || line == b"\n" {
            break;
        }
        header_buf.extend_from_slice(&line);
    }
    let content_len = parse_headers(&header_buf)?;
    let mut body = vec![0u8; content_len];
    reader.read_exact(&mut body).map_err(|err| FrameError::Io {
        detail: err.to_string(),
    })?;
    let payload = String::from_utf8(body).map_err(|err| FrameError::InvalidUtf8 {
        detail: err.to_string(),
    })?;
    Ok(Some(payload))
}

fn read_header_line_bounded<R: BufRead>(
    reader: &mut R,
    out: &mut Vec<u8>,
    remaining: usize,
) -> Result<usize, FrameError> {
    out.clear();
    loop {
        let avail = match reader.fill_buf() {
            Ok(buf) => buf,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => {
                return Err(FrameError::Io {
                    detail: err.to_string(),
                });
            }
        };
        if avail.is_empty() {
            return Ok(out.len());
        }
        let nl_pos = avail.iter().position(|&b| b == b'\n');
        let take = match nl_pos {
            Some(idx) => idx.saturating_add(1),
            None => avail.len(),
        };
        if out.len().saturating_add(take) > remaining {
            return Err(FrameError::InvalidHeaderLine);
        }
        if let Some(chunk) = avail.get(..take) {
            out.extend_from_slice(chunk);
        }
        reader.consume(take);
        if nl_pos.is_some() {
            return Ok(out.len());
        }
    }
}

pub fn read_exact_frame<R: Read>(reader: &mut R) -> Result<Option<String>, FrameError> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        let n = reader.read(&mut byte).map_err(|err| FrameError::Io {
            detail: err.to_string(),
        })?;
        if n == 0 {
            if buf.is_empty() {
                return Ok(None);
            }
            return Err(FrameError::IncompleteHeader);
        }
        if buf.len() >= MAX_HEADER_BYTES {
            return Err(FrameError::InvalidHeaderLine);
        }
        if let Some(&b) = byte.first() {
            buf.push(b);
        }
        if buf.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let header_end = buf.len().saturating_sub(4);
    let header_bytes = buf.get(..header_end).unwrap_or(&[]);
    let content_len = parse_headers(header_bytes)?;
    let mut body = vec![0u8; content_len];
    reader.read_exact(&mut body).map_err(|err| FrameError::Io {
        detail: err.to_string(),
    })?;
    let payload = String::from_utf8(body).map_err(|err| FrameError::InvalidUtf8 {
        detail: err.to_string(),
    })?;
    Ok(Some(payload))
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn parse_headers(header_bytes: &[u8]) -> Result<usize, FrameError> {
    let header_str = std::str::from_utf8(header_bytes).map_err(|err| FrameError::InvalidUtf8 {
        detail: err.to_string(),
    })?;
    let mut content_len: Option<usize> = None;
    for raw_line in header_str.split('\n') {
        let line = raw_line.trim_end_matches('\r').trim();
        if line.is_empty() {
            continue;
        }
        let (key, val) = line.split_once(':').ok_or(FrameError::InvalidHeaderLine)?;
        if key.trim().eq_ignore_ascii_case("content-length") {
            if content_len.is_some() {
                return Err(FrameError::DuplicateContentLength);
            }
            let parsed = parse_usize_strict(val.trim())?;
            content_len = Some(parsed);
        }
    }
    content_len.ok_or(FrameError::MissingContentLength)
}

fn parse_usize_strict(raw: &str) -> Result<usize, FrameError> {
    if raw.is_empty() {
        return Err(FrameError::InvalidContentLength {
            value: raw.to_owned(),
        });
    }
    let mut acc: usize = 0;
    for b in raw.bytes() {
        if !b.is_ascii_digit() {
            return Err(FrameError::InvalidContentLength {
                value: raw.to_owned(),
            });
        }
        let digit = usize::from(b.saturating_sub(b'0'));
        acc = acc
            .checked_mul(10)
            .and_then(|v| v.checked_add(digit))
            .ok_or_else(|| FrameError::InvalidContentLength {
                value: raw.to_owned(),
            })?;
        if acc > MAX_FRAME_BYTES {
            return Err(FrameError::InvalidContentLength {
                value: raw.to_owned(),
            });
        }
    }
    Ok(acc)
}
