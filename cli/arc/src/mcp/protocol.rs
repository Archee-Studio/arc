use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::mcp::error::{McpError, RpcError};
use crate::mcp::json::{JsonVal, encode_canonical, parse_json};
use crate::mcp::playground::register_playground_tools;
use crate::mcp::tools::TOOLS;

pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
pub const SERVER_NAME: &str = "arc-mcp";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const JSONRPC_VERSION: &str = "2.0";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RpcId {
    Int(i64),
    Str(String),
    Null,
}

impl RpcId {
    pub fn to_json(&self) -> JsonVal {
        match self {
            Self::Int(n) => JsonVal::Int(*n),
            Self::Str(s) => JsonVal::Str(s.clone()),
            Self::Null => JsonVal::Null,
        }
    }

    fn from_json(val: &JsonVal) -> Result<Self, RpcError> {
        match val {
            JsonVal::Int(n) => Ok(Self::Int(*n)),
            JsonVal::Str(s) => Ok(Self::Str(s.clone())),
            JsonVal::Null => Ok(Self::Null),
            JsonVal::Bool(_) | JsonVal::Float(_) | JsonVal::Arr(_) | JsonVal::Obj(_) => {
                Err(RpcError::invalid_request(
                    "JSON-RPC id must be string, integer, or null",
                ))
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    pub input_schema: JsonVal,
}

impl ToolDef {
    pub fn to_json(&self) -> JsonVal {
        JsonVal::obj_from([
            ("name", JsonVal::Str(self.name.clone())),
            ("description", JsonVal::Str(self.description.clone())),
            ("inputSchema", self.input_schema.clone()),
        ])
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolOutput {
    pub text: String,
    pub structured: JsonVal,
    pub pictures: Vec<String>,
    pub is_error: bool,
}

impl ToolOutput {
    pub fn ok(structured: JsonVal) -> Result<Self, RpcError> {
        let text = encode_canonical(&structured)
            .map_err(|err| RpcError::internal_error(err.to_string()))?;
        Ok(Self {
            text,
            structured,
            pictures: Vec::new(),
            is_error: false,
        })
    }

    pub fn err(structured: JsonVal) -> Result<Self, RpcError> {
        let text = encode_canonical(&structured)
            .map_err(|err| RpcError::internal_error(err.to_string()))?;
        Ok(Self {
            text,
            structured,
            pictures: Vec::new(),
            is_error: true,
        })
    }

    pub fn to_json(&self) -> JsonVal {
        let content_item = JsonVal::obj_from([
            ("type", JsonVal::Str("text".to_owned())),
            ("text", JsonVal::Str(self.text.clone())),
        ]);
        let mut content = vec![content_item];
        content.extend(self.pictures.iter().map(|one| {
            JsonVal::obj_from([
                ("data", JsonVal::Str(one.clone())),
                ("mimeType", JsonVal::from("image/png")),
                ("type", JsonVal::from("image")),
            ])
        }));
        let mut out = BTreeMap::from([
            ("content".to_owned(), JsonVal::Arr(content)),
            ("isError".to_owned(), JsonVal::Bool(self.is_error)),
        ]);
        if self.structured.as_obj().is_some() {
            let _ = out.insert("structuredContent".to_owned(), self.structured.clone());
        }
        JsonVal::Obj(out)
    }
}

pub type ToolHandler = fn(&BTreeMap<String, JsonVal>) -> Result<ToolOutput, RpcError>;
pub type WorkspaceToolHandler =
    fn(&Path, &BTreeMap<String, JsonVal>) -> Result<ToolOutput, RpcError>;

enum HandlerKind {
    Pure(ToolHandler),
    Workspace(WorkspaceToolHandler),
}

struct ToolEntry {
    def: ToolDef,
    handler: HandlerKind,
}

impl fmt::Debug for ToolEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToolEntry")
            .field("def", &self.def)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
pub struct McpServer {
    tools: BTreeMap<String, ToolEntry>,
    workspace_root: Option<PathBuf>,
}

impl McpServer {
    pub fn new() -> Self {
        Self {
            tools: BTreeMap::new(),
            workspace_root: None,
        }
    }

    pub fn with_builtins() -> Result<Self, McpError> {
        let mut server = Self::new();
        register_playground_tools(&mut server)?;
        Ok(server)
    }

    pub fn with_builtins_in(root: PathBuf) -> Result<Self, McpError> {
        let mut server = Self {
            tools: BTreeMap::new(),
            workspace_root: Some(root),
        };
        register_playground_tools(&mut server)?;
        Ok(server)
    }

    pub fn set_workspace_root(&mut self, root: PathBuf) {
        self.workspace_root = Some(root);
    }

    pub fn register_tool(
        &mut self,
        def: ToolDef,
        handler: ToolHandler,
    ) -> Result<(), McpError> {
        if self.tools.contains_key(&def.name) {
            return Err(McpError::DuplicateTool(def.name));
        }
        let key = def.name.clone();
        self.tools.insert(
            key,
            ToolEntry {
                def,
                handler: HandlerKind::Pure(handler),
            },
        );
        Ok(())
    }

    pub fn register_workspace_tool(
        &mut self,
        def: ToolDef,
        handler: WorkspaceToolHandler,
    ) -> Result<(), McpError> {
        if self.tools.contains_key(&def.name) {
            return Err(McpError::DuplicateTool(def.name));
        }
        let key = def.name.clone();
        self.tools.insert(
            key,
            ToolEntry {
                def,
                handler: HandlerKind::Workspace(handler),
            },
        );
        Ok(())
    }

    fn resolve_workspace_root(&self) -> Result<PathBuf, RpcError> {
        match &self.workspace_root {
            Some(root) => Ok(root.clone()),
            None => env::current_dir()
                .map_err(|err| RpcError::internal_error(format!("workspace root unavailable: {err}"))),
        }
    }

    pub fn tool_names(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self.tools.keys().map(String::as_str).collect();
        out.extend(TOOLS.iter().map(|one| one.name));
        out.sort_unstable();
        out
    }

    pub fn handle_json(&self, raw: &str) -> Option<String> {
        let resp = match parse_json(raw) {
            Ok(msg) => self.handle_value(&msg)?,
            Err(err) => error_response(RpcId::Null, RpcError::parse_error(err.to_string())),
        };
        Some(encode_or_internal(&resp))
    }

    pub fn handle_value(&self, msg: &JsonVal) -> Option<JsonVal> {
        let Some(obj) = msg.as_obj() else {
            return Some(error_response(
                RpcId::Null,
                RpcError::invalid_request("JSON-RPC message must be an object"),
            ));
        };

        let has_id = obj.contains_key("id");
        let id = match obj.get("id") {
            Some(raw_id) => match RpcId::from_json(raw_id) {
                Ok(parsed) => parsed,
                Err(err) => return Some(error_response(RpcId::Null, err)),
            },
            None => RpcId::Null,
        };

        if obj.get("jsonrpc").and_then(JsonVal::as_str) != Some(JSONRPC_VERSION) {
            return Some(error_response(
                id,
                RpcError::invalid_request("jsonrpc field must be \"2.0\""),
            ));
        }

        let Some(method) = obj.get("method").and_then(JsonVal::as_str) else {
            return Some(error_response(
                id,
                RpcError::invalid_request("method field must be a string"),
            ));
        };

        if !has_id {
            return None;
        }

        let params = obj.get("params");
        let result = self.dispatch_method(method, params);
        Some(match result {
            Ok(val) => ok_response(id, val),
            Err(err) => error_response(id, err),
        })
    }

    fn dispatch_method(
        &self,
        method: &str,
        params: Option<&JsonVal>,
    ) -> Result<JsonVal, RpcError> {
        match method {
            "initialize" => Ok(build_initialize_result()),
            "ping" => Ok(JsonVal::empty_obj()),
            "tools/list" => Ok(self.build_tools_list()),
            "tools/call" => self.handle_tool_call(params),
            other => Err(RpcError::method_not_found(other)),
        }
    }

    fn build_tools_list(&self) -> JsonVal {
        let own = TOOLS.iter().map(|one| one.def().to_json());
        let items = own.chain(self.tools.values().map(|entry| entry.def.to_json())).collect();
        JsonVal::obj_from([("tools", JsonVal::Arr(items))])
    }

    fn handle_tool_call(&self, params: Option<&JsonVal>) -> Result<JsonVal, RpcError> {
        let Some(params_obj) = params.and_then(JsonVal::as_obj) else {
            return Err(RpcError::invalid_params(
                "tools/call params must be an object",
            ));
        };
        let Some(name) = params_obj.get("name").and_then(JsonVal::as_str) else {
            return Err(RpcError::invalid_params(
                "tools/call requires string field 'name'",
            ));
        };
        let empty_args = BTreeMap::new();
        let args = match params_obj.get("arguments") {
            None | Some(JsonVal::Null) => &empty_args,
            Some(JsonVal::Obj(map)) => map,
            Some(_) => {
                return Err(RpcError::invalid_params(
                    "tools/call 'arguments' must be an object",
                ));
            }
        };

        if let Some(tool) = TOOLS.iter().find(|one| one.name == name) {
            return Ok(tool.run(&self.resolve_workspace_root()?, args)?.to_json());
        }
        let Some(entry) = self.tools.get(name) else {
            return Err(RpcError::invalid_params(format!("unknown tool: {name}")));
        };
        let output = match entry.handler {
            HandlerKind::Pure(handler) => handler(args)?,
            HandlerKind::Workspace(handler) => {
                let root = self.resolve_workspace_root()?;
                handler(&root, args)?
            }
        };
        Ok(output.to_json())
    }
}

fn build_initialize_result() -> JsonVal {
    let tools_cap = JsonVal::obj_from([("listChanged", JsonVal::Bool(false))]);
    let capabilities = JsonVal::obj_from([("tools", tools_cap)]);
    let server_info = JsonVal::obj_from([
        ("name", JsonVal::Str(SERVER_NAME.to_owned())),
        ("version", JsonVal::Str(SERVER_VERSION.to_owned())),
    ]);
    JsonVal::obj_from([
        ("capabilities", capabilities),
        (
            "protocolVersion",
            JsonVal::Str(MCP_PROTOCOL_VERSION.to_owned()),
        ),
        ("serverInfo", server_info),
    ])
}

fn encode_or_internal(resp: &JsonVal) -> String {
    match encode_canonical(resp) {
        Ok(encoded) => encoded,
        Err(_err) => {
            "{\"error\":{\"code\":-32603,\"message\":\"failed to encode response\"},\"id\":null,\"jsonrpc\":\"2.0\"}"
                .to_owned()
        }
    }
}

pub fn ok_response(id: RpcId, result: JsonVal) -> JsonVal {
    JsonVal::obj_from([
        ("id", id.to_json()),
        ("jsonrpc", JsonVal::Str(JSONRPC_VERSION.to_owned())),
        ("result", result),
    ])
}

pub fn error_response(id: RpcId, error: RpcError) -> JsonVal {
    JsonVal::obj_from([
        ("error", error.to_json()),
        ("id", id.to_json()),
        ("jsonrpc", JsonVal::Str(JSONRPC_VERSION.to_owned())),
    ])
}
