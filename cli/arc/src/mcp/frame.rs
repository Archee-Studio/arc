use arc_sys::io::{WireReader, WireWriter};

use crate::mcp::error::McpError;

pub fn encode_wire_frame(payload: &str) -> Result<Vec<u8>, McpError> {
    let mut writer = WireWriter::with_capacity(payload.len().saturating_add(4));
    writer
        .write_str(payload)
        .map_err(|err| McpError::IoCodec(err.to_string()))?;
    Ok(writer.into_bytes())
}

pub fn decode_wire_frame(bytes: &[u8]) -> Result<String, McpError> {
    let mut reader = WireReader::new(bytes);
    let payload = reader
        .read_str()
        .map_err(|err| McpError::IoCodec(err.to_string()))?;
    if !reader.is_empty() {
        return Err(McpError::InvalidFrame(format!(
            "unexpected {} trailing bytes",
            reader.remaining()
        )));
    }
    Ok(payload.to_owned())
}

pub fn encode_line_frame(payload: &str) -> Result<String, McpError> {
    if payload.contains('\n') || payload.contains('\r') {
        return Err(McpError::InvalidFrame(
            "line frame payload contains newline".to_owned(),
        ));
    }
    let mut out = String::with_capacity(payload.len().saturating_add(1));
    out.push_str(payload);
    out.push('\n');
    Ok(out)
}

pub fn decode_line_frame(line: &str) -> &str {
    let trimmed = line.strip_suffix('\n').unwrap_or(line);
    trimmed.strip_suffix('\r').unwrap_or(trimmed)
}
