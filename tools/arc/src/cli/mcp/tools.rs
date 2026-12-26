use serde_json::{Value, json};

pub(super) fn tools_list() -> Value {
    let mut payload = json!({
        "tools": [
            {
                "name": "arc_check",
                "description": "Single-call check: fmt --check, static lints, verify --brief --headroom, and M6 summary",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "file": { "type": "string", "description": "Path to .arcl file" },
                        "part": { "type": "string", "description": "Optional part name" },
                        "params": { "type": "string", "description": "Optional JSON params file" },
                        "rules": { "type": "array", "items": { "type": "string" } },
                        "json": { "type": "boolean" }
                    },
                    "required": ["file"]
                }
            },
            {
                "name": "arc_verify",
                "description": "Verify an Arc design file or folder against checks, clashes, and optional rules",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "file": { "type": "string" },
                        "part": { "type": "string" },
                        "params": { "type": "string" },
                        "rules": { "type": "array", "items": { "type": "string" } },
                        "brief": { "type": "boolean" },
                        "headroom": { "type": "boolean" },
                        "json": { "type": "boolean" }
                    },
                    "required": ["file"]
                }
            },
            {
                "name": "arc_fmt",
                "description": "Format a .arcl or .arql file or check formatting drift",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "file": { "type": "string" },
                        "check": { "type": "boolean" },
                        "fix": { "type": "boolean" },
                        "width": { "type": "integer" }
                    },
                    "required": ["file"]
                }
            },
            {
                "name": "arc_read",
                "description": "Read a design tree or specific value paths with optional provenance",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "file": { "type": "string" },
                        "paths": { "type": "array", "items": { "type": "string" } },
                        "why": { "type": "boolean" },
                        "params": { "type": "string" }
                    },
                    "required": ["file"]
                }
            },
            {
                "name": "arc_sig",
                "description": "Print a compact one-line-per-part signature map for a file or folder",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "filter": { "type": "string" },
                        "json": { "type": "boolean" }
                    },
                    "required": ["path"]
                }
            },
            {
                "name": "arc_explain",
                "description": "Explain an Arc diagnostic code or list all codes",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "code": { "type": "string" },
                        "list": { "type": "boolean" },
                        "json": { "type": "boolean" }
                    }
                }
            },
            {
                "name": "arc_scan_lift",
                "description": "Reverse-engineer an STL, OBJ, PLY, or XYZ 3D scan into parametric .arcl with PCA alignment, caliper calibration, and design-intent recovery",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "file": { "type": "string", "description": "Path to .stl, .obj, .ply, or .xyz scan" },
                        "align": { "type": "boolean", "description": "Auto-align tilted scan using PCA" },
                        "caliper": { "type": "number", "description": "Uniformly scale mesh span to measured mm" },
                        "caliper_axis": { "type": "string", "description": "Optional caliper axis: x, y, or z" },
                        "snap_tol": { "type": "number", "description": "Nominal snapping tolerance in mm" },
                        "out": { "type": "string", "description": "Optional output .arcl file path" },
                        "json": { "type": "boolean" }
                    },
                    "required": ["file"]
                }
            },
            {
                "name": "arc_scan_probe",
                "description": "Interrogate a 3D scan mesh with ScanRuler slices, rays, planes, and hole pattern measurements",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "file": { "type": "string", "description": "Path to .stl, .obj, or .ply scan mesh" },
                        "slice": { "type": "string", "description": "Cross-section slice spec, e.g. z=10" },
                        "ray": { "type": "string", "description": "Ray spec OX,OY,OZ:DX,DY,DZ" },
                        "planes": { "type": "boolean" },
                        "holes": { "type": "boolean" },
                        "json": { "type": "boolean" }
                    },
                    "required": ["file"]
                }
            },
            {
                "name": "arc_scan_intent",
                "description": "Recover edge fillets, periodic tooth profiles, axial threads, sheet bends, and inferred ISO tolerances from a 3D scan mesh",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "file": { "type": "string", "description": "Path to .stl, .obj, or .ply scan mesh" },
                        "json": { "type": "boolean" }
                    },
                    "required": ["file"]
                }
            },
            {
                "name": "arc_scan_fai",
                "description": "Run First Article Inspection comparing a measured scan file against a nominal scan or .arcl design",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "scan": { "type": "string", "description": "Path to measured scan file" },
                        "nominal": { "type": "string", "description": "Path to nominal scan or .arcl design" },
                        "tol": { "type": "number", "description": "Tolerance band in mm" },
                        "out": { "type": "string", "description": "Optional output markdown report path" },
                        "json": { "type": "boolean" }
                    },
                    "required": ["scan", "nominal"]
                }
            }
        ]
    });
    if let Some(arr) = payload.get_mut("tools").and_then(Value::as_array_mut) {
        arr.extend(super::scan_tools::tool_defs());
    }
    payload
}
