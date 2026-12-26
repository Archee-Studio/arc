use serde_json::{Value, json};

use crate::Outcome;
use crate::cli::scan;

pub(super) fn tool_defs() -> Vec<Value> {
    vec![
        json!({
            "name": "arc_scan_clean",
            "description": "Preprocess a 3D scan mesh with voxel clustering, Taubin smoothing, degenerate/noise removal, and optional hole filling",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": { "type": "string", "description": "Path to .stl, .obj, or .ply scan mesh" },
                    "voxel": { "type": "number", "description": "Voxel grid clustering size in mm (default 0.5)" },
                    "smooth": { "type": "integer", "description": "Taubin smoothing iterations (default 2)" },
                    "fill_holes": { "type": "boolean", "description": "Fill open boundary loops" },
                    "out": { "type": "string", "description": "Optional output cleaned binary STL path" },
                    "json": { "type": "boolean" }
                },
                "required": ["file"]
            }
        }),
        json!({
            "name": "arc_scan_segment",
            "description": "Segment a multi-part scan mesh into individual components, detect mating relations, and emit a multi-part .arcl assembly",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": { "type": "string", "description": "Path to .stl, .obj, or .ply multi-part scan mesh" },
                    "tol": { "type": "number", "description": "Contact tolerance in mm (default 0.5)" },
                    "out": { "type": "string", "description": "Optional output multi-part .arcl path" },
                    "json": { "type": "boolean" }
                },
                "required": ["file"]
            }
        }),
        json!({
            "name": "arc_scan_loft",
            "description": "Lift a freeform scan mesh into cross-section loft stations and parametric .arcl",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": { "type": "string", "description": "Path to .stl, .obj, or .ply scan mesh" },
                    "stations": { "type": "integer", "description": "Number of loft cross-section stations (default 8)" },
                    "tol": { "type": "number", "description": "Contour simplification tolerance in mm (default 0.25)" },
                    "out": { "type": "string", "description": "Optional output .arcl path" },
                    "json": { "type": "boolean" }
                },
                "required": ["file"]
            }
        }),
        json!({
            "name": "arc_scan_datum",
            "description": "Extract Datum A/B/C planes, flatness, 4x4 alignment transform, and .arcl PMI callouts from a 3D scan mesh",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": { "type": "string", "description": "Path to .stl, .obj, or .ply scan mesh" },
                    "json": { "type": "boolean" }
                },
                "required": ["file"]
            }
        }),
    ]
}

pub(super) fn dispatch(name: &str, args: &Value) -> Option<Result<Outcome, String>> {
    match name {
        "arc_scan_clean" => Some(scan::mcp_clean(args)),
        "arc_scan_segment" => Some(scan::mcp_segment(args)),
        "arc_scan_loft" => Some(scan::mcp_loft(args)),
        "arc_scan_datum" => Some(scan::mcp_datum(args)),
        _ => None,
    }
}
