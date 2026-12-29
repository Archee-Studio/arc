use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;

use crate::error::PlaygroundError;
use crate::json::{JsonVal, encode_json};

const MAX_HEADER_BYTES: usize = 65_536;
const MAX_BODY_BYTES: usize = 1_048_576;

#[derive(Debug, Clone)]
pub(crate) struct HttpRequest {
    pub(crate) method: String,
    pub(crate) decoded_path: Option<String>,
    pub(crate) headers: BTreeMap<String, String>,
    pub(crate) body: Vec<u8>,
}

impl HttpRequest {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }
}

pub(crate) fn read_request(stream: &mut TcpStream) -> Result<Option<HttpRequest>, PlaygroundError> {
    let mut buf = Vec::new();
    let mut chunk = [0_u8; 4096];
    let header_end = loop {
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        if buf.len() >= MAX_HEADER_BYTES {
            return Err(PlaygroundError::InvalidSpec(
                "HTTP header too large".to_owned(),
            ));
        }
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            if buf.is_empty() {
                return Ok(None);
            }
            return Err(PlaygroundError::InvalidSpec(
                "incomplete HTTP request".to_owned(),
            ));
        }
        if let Some(slice) = chunk.get(..n) {
            buf.extend_from_slice(slice);
        }
    };

    let head_bytes = buf
        .get(..header_end)
        .ok_or_else(|| PlaygroundError::InvalidSpec("invalid header slice".to_owned()))?;
    let head_str = std::str::from_utf8(head_bytes)
        .map_err(|err| PlaygroundError::InvalidSpec(err.to_string()))?;
    let mut lines = head_str.split("\r\n");
    let first_line = lines
        .next()
        .ok_or_else(|| PlaygroundError::InvalidSpec("missing request line".to_owned()))?;
    let mut parts = first_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| PlaygroundError::InvalidSpec("missing HTTP method".to_owned()))?
        .to_owned();
    let target = parts
        .next()
        .ok_or_else(|| PlaygroundError::InvalidSpec("missing HTTP target".to_owned()))?;
    let raw_path = target.split('?').next().unwrap_or(target).to_owned();

    let mut headers = BTreeMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_owned();
            if key == "content-length"
                && let Some(prev) = headers.get(&key)
                && prev != &val
            {
                return Err(PlaygroundError::InvalidSpec(
                    "conflicting Content-Length headers".to_owned(),
                ));
            }
            let _ = headers.insert(key, val);
        }
    }

    if headers.contains_key("transfer-encoding") {
        return Err(PlaygroundError::InvalidSpec(
            "Transfer-Encoding is not supported".to_owned(),
        ));
    }

    let content_len = match headers.get("content-length") {
        None => 0,
        Some(v) => {
            if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) {
                return Err(PlaygroundError::InvalidSpec(format!(
                    "invalid Content-Length header: {v}"
                )));
            }
            v.parse::<usize>().map_err(|err| {
                PlaygroundError::InvalidSpec(format!("invalid Content-Length header: {err}"))
            })?
        }
    };
    if content_len > MAX_BODY_BYTES {
        return Err(PlaygroundError::InvalidSpec(
            "HTTP request body too large".to_owned(),
        ));
    }

    let body_start = header_end.saturating_add(4);
    let mut body = buf.get(body_start..).unwrap_or(&[]).to_vec();
    while body.len() < content_len {
        let remaining = content_len.saturating_sub(body.len());
        let to_read = remaining.min(chunk.len());
        let Some(dest) = chunk.get_mut(..to_read) else {
            break;
        };
        let n = stream.read(dest)?;
        if n == 0 {
            return Err(PlaygroundError::InvalidSpec(
                "truncated HTTP request body".to_owned(),
            ));
        }
        if let Some(slice) = chunk.get(..n) {
            body.extend_from_slice(slice);
        }
    }
    body.truncate(content_len);

    let decoded_path = validate_and_decode_path(&raw_path);
    Ok(Some(HttpRequest {
        method,
        decoded_path,
        headers,
        body,
    }))
}

pub(crate) fn is_valid_loopback_host(host: &str) -> bool {
    let Some((name, port_str)) = host.rsplit_once(':') else {
        return false;
    };
    if name != "localhost" && name != "127.0.0.1" {
        return false;
    }
    if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    port_str.parse::<u16>().is_ok_and(|p| p > 0)
}

pub(crate) fn is_valid_origin(origin: &str, host: &str) -> bool {
    let rest = if let Some(r) = origin.strip_prefix("http://") {
        r
    } else if let Some(r) = origin.strip_prefix("https://") {
        r
    } else {
        return false;
    };
    let origin_host = rest.split('/').next().unwrap_or("");
    if origin_host.contains('@')
        || origin_host.contains('?')
        || origin_host.contains('#')
        || origin_host.bytes().any(|b| b.is_ascii_whitespace())
    {
        return false;
    }
    origin_host == host
}

pub(crate) fn validate_and_decode_path(raw_path: &str) -> Option<String> {
    if !raw_path.starts_with('/')
        || raw_path.contains('\0')
        || raw_path.contains('\\')
        || raw_path.contains("..")
    {
        return None;
    }
    let decoded = percent_decode(raw_path)?;
    if !decoded.starts_with('/') || decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    for segment in decoded.split('/') {
        if segment == ".." {
            return None;
        }
    }
    Some(decoded)
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0_usize;
    while idx < bytes.len() {
        let b = *bytes.get(idx)?;
        if b == b'%' {
            let hi = hex_nibble(*bytes.get(idx.checked_add(1)?)?)?;
            let lo = hex_nibble(*bytes.get(idx.checked_add(2)?)?)?;
            let val = hi.wrapping_shl(4) | lo;
            if val == 0 {
                return None;
            }
            out.push(val);
            idx = idx.saturating_add(3);
        } else {
            out.push(b);
            idx = idx.saturating_add(1);
        }
    }
    String::from_utf8(out).ok()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b.saturating_sub(b'0')),
        b'a'..=b'f' => Some(b.saturating_sub(b'a').saturating_add(10)),
        b'A'..=b'F' => Some(b.saturating_sub(b'A').saturating_add(10)),
        _ => None,
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

pub(crate) fn write_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    cache_control: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nCache-Control: {cache_control}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

pub(crate) fn write_json_error(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    message: &str,
) -> std::io::Result<()> {
    let mut map = BTreeMap::new();
    let _ = map.insert("error".to_owned(), JsonVal::Str(message.to_owned()));
    let body = encode_json(&JsonVal::Obj(map))
        .unwrap_or_else(|_| "{\"error\":\"internal error\"}".to_owned());
    write_response(
        stream,
        status,
        reason,
        "application/json; charset=utf-8",
        "no-store",
        body.as_bytes(),
    )
}

pub(crate) fn write_sse_headers(stream: &mut TcpStream) -> std::io::Result<()> {
    let header = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n: hello\n\n";
    stream.write_all(header.as_bytes())?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};

    use super::read_request;

    fn read_raw(raw: &[u8]) -> Result<Option<super::HttpRequest>, crate::error::PlaygroundError> {
        let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) else {
            return Err(crate::error::PlaygroundError::InvalidSpec("bind failed".to_owned()));
        };
        let Ok(addr) = listener.local_addr() else {
            return Err(crate::error::PlaygroundError::InvalidSpec("addr failed".to_owned()));
        };
        let Ok(mut client) = TcpStream::connect(addr) else {
            return Err(crate::error::PlaygroundError::InvalidSpec("connect failed".to_owned()));
        };
        let Ok((mut server, _)) = listener.accept() else {
            return Err(crate::error::PlaygroundError::InvalidSpec("accept failed".to_owned()));
        };
        let _w = client.write_all(raw);
        let _s = client.shutdown(std::net::Shutdown::Write);
        drop(client);
        read_request(&mut server)
    }

    #[test]
    fn rejects_invalid_conflicting_content_length_and_truncated_body() {
        assert!(read_raw(b"POST /check HTTP/1.1\r\nHost: 127.0.0.1:80\r\nContent-Length: abc\r\n\r\n").is_err());
        assert!(read_raw(b"POST /check HTTP/1.1\r\nHost: 127.0.0.1:80\r\nContent-Length: +5\r\n\r\n12345").is_err());
        assert!(read_raw(b"POST /check HTTP/1.1\r\nHost: 127.0.0.1:80\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n").is_err());
        assert!(read_raw(b"POST /check HTTP/1.1\r\nHost: 127.0.0.1:80\r\nContent-Length: 2\r\nContent-Length: 5\r\n\r\nab").is_err());
        assert!(read_raw(b"POST /check HTTP/1.1\r\nHost: 127.0.0.1:80\r\nContent-Length: 10\r\n\r\nabc").is_err());
    }
}
