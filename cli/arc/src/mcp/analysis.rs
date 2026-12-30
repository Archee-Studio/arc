use std::collections::BTreeMap;

use crate::mcp::error::RpcError;
use crate::mcp::json::JsonVal;

pub(crate) fn reject_unknown_in(
    args: &BTreeMap<String, JsonVal>,
    allowed: &[&str],
    ctx: Option<&str>,
) -> Result<(), RpcError> {
    for key in args.keys() {
        if !allowed.contains(&key.as_str()) {
            let msg = match ctx {
                Some(label) => format!("unexpected field '{key}' in {label}"),
                None => format!("unexpected argument '{key}'"),
            };
            return Err(RpcError::invalid_params(msg));
        }
    }
    Ok(())
}
