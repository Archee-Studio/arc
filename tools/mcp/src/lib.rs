mod analysis;
mod error;
mod frame;
mod json;
mod json_encode;
mod json_parse;
mod playground;
mod playground_fs;
mod playground_schema;
mod protocol;
mod sig;
mod sig_fmt;
mod skill;
mod tools;
mod verify;
mod workload;

#[cfg(test)]
mod playground_tests;

pub use error::{
    INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST, JsonError, METHOD_NOT_FOUND, McpError,
    PARSE_ERROR, RpcError,
};
pub use frame::{decode_line_frame, decode_wire_frame, encode_line_frame, encode_wire_frame};
pub use json::JsonVal;
pub use json_encode::{encode_canonical, encode_pretty};
pub use json_parse::parse_json;
pub use protocol::{
    JSONRPC_VERSION, MCP_PROTOCOL_VERSION, McpServer, RpcId, SERVER_NAME, SERVER_VERSION, ToolDef,
    ToolHandler, ToolOutput, WorkspaceToolHandler, error_response, ok_response,
};
pub use tools::register_builtin_tools;
