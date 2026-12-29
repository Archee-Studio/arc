use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use arc_syntax::{Expr, File, ItemKind, PartMember, parse};
use arc_units::{DimBridge, WorkloadDim, WorkloadProfile};

use crate::analysis::{reject_unknown, resolve_input};
use crate::error::{McpError, RpcError};
use crate::json::JsonVal;
use crate::protocol::{McpServer, ToolDef, ToolOutput};

#[derive(Default)]
struct WorkloadSignals {
    has_dim1: bool,
    has_dim2: bool,
    has_dim3: bool,
    has_dim4: bool,
    has_paper: bool,
    has_mcad_solid: bool,
    has_cam: bool,
    has_ecad: bool,
    labels: BTreeSet<&'static str>,
}

impl WorkloadSignals {
    fn mark_dim1(&mut self, label: &'static str) {
        self.has_dim1 = true;
        self.labels.insert(label);
    }

    fn mark_dim2(&mut self, label: &'static str) {
        self.has_dim2 = true;
        self.labels.insert(label);
    }

    fn mark_dim3(&mut self, label: &'static str) {
        self.has_dim3 = true;
        self.labels.insert(label);
    }

    fn mark_dim4(&mut self, label: &'static str) {
        self.has_dim4 = true;
        self.labels.insert(label);
    }

    fn into_profile(self) -> (WorkloadProfile, Vec<&'static str>) {
        let primary = if self.has_paper || (self.has_dim2 && !self.has_dim3) {
            WorkloadDim::Dim2
        } else if self.has_dim3 {
            WorkloadDim::Dim3
        } else if self.has_dim4 {
            WorkloadDim::Dim4
        } else if self.has_dim1 {
            WorkloadDim::Dim1
        } else {
            WorkloadDim::Dim0
        };

        let mut profile = WorkloadProfile::pure(primary);

        if self.has_dim1 && self.has_dim2 && primary == WorkloadDim::Dim2 {
            profile = profile.with_bridge(DimBridge::lift(
                WorkloadDim::Dim1,
                WorkloadDim::Dim2,
                "datum_to_paper",
                "planar_layout_and_views",
            ));
        }
        if self.has_dim1 && self.has_dim3 && !self.has_dim2 {
            profile = profile.with_bridge(DimBridge::lift(
                WorkloadDim::Dim1,
                WorkloadDim::Dim3,
                "datum_to_solid",
                "spatial_envelope_and_brep",
            ));
        }
        if self.has_dim2 && self.has_dim3 {
            if primary == WorkloadDim::Dim2 {
                profile = profile.with_bridge(DimBridge::lift(
                    WorkloadDim::Dim2,
                    WorkloadDim::Dim3,
                    "paper_to_solid",
                    "thickness_and_brep_topology",
                ));
            } else {
                profile = profile.with_bridge(DimBridge::project(
                    WorkloadDim::Dim3,
                    WorkloadDim::Dim2,
                    "solid_to_paper",
                    "depth_and_hidden_topology",
                ));
            }
        }
        if self.has_dim3 && self.has_dim4 {
            profile = profile.with_bridge(DimBridge::lift(
                WorkloadDim::Dim3,
                WorkloadDim::Dim4,
                "solid_to_sim",
                "time_state_and_contact_forces",
            ));
        } else if self.has_dim2 && self.has_dim4 && !self.has_dim3 {
            profile = profile.with_bridge(DimBridge::lift(
                WorkloadDim::Dim2,
                WorkloadDim::Dim4,
                "paper_to_sim",
                "solid_geometry_and_time_state",
            ));
        } else if self.has_dim1 && self.has_dim4 && !self.has_dim2 && !self.has_dim3 {
            profile = profile.with_bridge(DimBridge::lift(
                WorkloadDim::Dim1,
                WorkloadDim::Dim4,
                "datum_to_sim",
                "spatial_geometry_and_time_state",
            ));
        }
        if self.has_ecad && (self.has_mcad_solid || self.has_paper) {
            let dim = if self.has_dim3 {
                WorkloadDim::Dim3
            } else if self.has_dim2 {
                WorkloadDim::Dim2
            } else {
                WorkloadDim::Dim1
            };
            profile = profile.with_bridge(DimBridge::cross_domain(
                dim,
                "ecad_mcad_coupling",
                "electrical_and_mechanical_interfaces",
            ));
        }
        if self.has_cam && self.has_mcad_solid {
            profile = profile.with_bridge(DimBridge::cross_domain(
                WorkloadDim::Dim3,
                "solid_to_cam",
                "toolpaths_and_machining_setups",
            ));
        }

        let signals: Vec<&'static str> = self.labels.into_iter().collect();
        (profile, signals)
    }
}

pub(crate) fn register_workload_tools(server: &mut McpServer) -> Result<(), McpError> {
    server.register_workspace_tool(
        ToolDef {
            name: "arc_workload".to_owned(),
            description:
                "Classify .arcl source into WorkloadDim (Dim0..Dim4), pure-2D status, and active DimBridges"
                    .to_owned(),
            input_schema: schema_workload(),
        },
        tool_arc_workload,
    )
}

fn schema_workload() -> JsonVal {
    let str_schema = JsonVal::obj_from([("type", JsonVal::from("string"))]);
    JsonVal::obj_from([
        ("additionalProperties", JsonVal::Bool(false)),
        (
            "properties",
            JsonVal::obj_from([("path", str_schema.clone()), ("source", str_schema)]),
        ),
        ("type", JsonVal::from("object")),
    ])
}

fn classify_file(file: &File) -> (WorkloadProfile, Vec<&'static str>) {
    let mut signals = WorkloadSignals::default();
    for item in &file.items {
        match &item.kind {
            ItemKind::Use(decl) => scan_use_path(&decl.path.segments, &mut signals),
            ItemKind::Port(_) => signals.mark_dim1("port_decl"),
            ItemKind::Part(part) => scan_members(&part.members, &mut signals),
            ItemKind::Package(_)
            | ItemKind::Workspace(_)
            | ItemKind::Unit(_)
            | ItemKind::Fn(_)
            | ItemKind::Type(_)
            | ItemKind::Enum(_)
            | ItemKind::Trait(_)
            | ItemKind::Layer(_)
            | ItemKind::Invariant(_)
            | ItemKind::Prop(_)
            | ItemKind::Spec(_)
            | ItemKind::Test(_) => {}
        }
    }
    signals.into_profile()
}

fn scan_use_path(segments: &[String], signals: &mut WorkloadSignals) {
    let joined = segments.join(".");
    if joined.starts_with("std.paper") {
        signals.has_paper = true;
        signals.mark_dim2("use:std.paper");
    } else if joined.starts_with("std.ecad.pcb") {
        signals.has_ecad = true;
        signals.mark_dim2("use:std.ecad.pcb");
    } else if joined.starts_with("std.ecad") {
        signals.has_ecad = true;
        signals.mark_dim1("use:std.ecad");
    } else if joined.starts_with("std.mcad.shape") || joined.starts_with("std.mcad.mesh") {
        signals.has_mcad_solid = true;
        signals.mark_dim3("use:std.mcad.solid");
    } else if joined.starts_with("std.bim") {
        signals.has_mcad_solid = true;
        signals.mark_dim3("use:std.bim");
    } else if joined.starts_with("std.cam") {
        signals.has_cam = true;
        signals.mark_dim3("use:std.cam");
    } else if joined.starts_with("std.physics") {
        signals.mark_dim4("use:std.physics");
    } else if joined.starts_with("std.robotics") {
        signals.mark_dim4("use:std.robotics");
    } else if joined.starts_with("std.core.solver") {
        signals.mark_dim4("use:std.core.solver");
    } else if joined.starts_with("std.core.norm")
        || joined.starts_with("std.core.budget")
        || joined.starts_with("std.core.reliability")
        || joined.starts_with("std.control")
    {
        signals.mark_dim1("use:std.stackup_or_control");
    } else if joined.starts_with("std.mcad") {
        signals.mark_dim1("use:std.mcad");
    }
}

fn scan_members(members: &[PartMember], signals: &mut WorkloadSignals) {
    for member in members {
        match member {
            PartMember::Attributed { member: inner, .. } => {
                scan_members(std::slice::from_ref(inner), signals);
            }
            PartMember::Solve { .. }
            | PartMember::Eq { .. }
            | PartMember::Minimize { .. }
            | PartMember::Maximize { .. } => signals.mark_dim1("solve_eq"),
            PartMember::Connect { .. } | PartMember::Port { .. } => {
                signals.mark_dim1("port_connect");
            }
            PartMember::Rel { .. } => signals.mark_dim3("rel_predicate"),
            PartMember::Join { .. } => {
                signals.has_mcad_solid = true;
                signals.mark_dim3("join_spatial");
            }
            PartMember::Let { value, .. } | PartMember::Expr { expr: value, .. } => {
                scan_expr(value, signals);
            }
            PartMember::Assign { value, .. } => scan_expr(value, signals),
            PartMember::Invariant { expr, .. } => scan_expr(expr, signals),
            PartMember::Case { members: inner, .. }
            | PartMember::Sweep { members: inner, .. } => scan_members(inner, signals),
            PartMember::If {
                then_members,
                else_members,
                ..
            } => {
                scan_members(then_members, signals);
                scan_members(else_members, signals);
            }
        }
    }
}

fn classify_ctor_name(name: &str, signals: &mut WorkloadSignals) {
    match name {
        "Cad" | "Sheet" | "Title" | "Dim" | "Mark" | "Detail" | "Open" | "Split" => {
            signals.has_paper = true;
            signals.mark_dim2("ctor:paper_2d");
        }
        "Extrude" | "Revolve" | "Loft" | "Sweep" | "Box" | "Cylinder" | "Sphere" | "Cone"
        | "Torus" | "Mesh" | "Solid" => {
            signals.has_mcad_solid = true;
            signals.mark_dim3("ctor:solid_3d");
        }
        "ProblemIr" | "SolverForm" | "VerificationPolicy" | "Dynamics" | "Trajectory" => {
            signals.mark_dim4("ctor:sim_4d");
        }
        _ => {}
    }
}

fn scan_expr(expr: &Expr, signals: &mut WorkloadSignals) {
    match expr {
        Expr::StructLit {
            target,
            fields,
            spread,
            ..
        } => {
            if let Some(last) = target.segments.last() {
                classify_ctor_name(last, signals);
            }
            for field in fields {
                if let Some(val) = &field.value {
                    scan_expr(val, signals);
                }
            }
            if let Some(sp) = spread {
                scan_expr(sp, signals);
            }
        }
        Expr::Call { callee, args, .. } => {
            if let Expr::Ident { name, .. } = callee.as_ref() {
                classify_ctor_name(name, signals);
            }
            for arg in args {
                scan_expr(arg, signals);
            }
        }
        Expr::List { items, .. } | Expr::Tuple { items, .. } => {
            for item in items {
                scan_expr(item, signals);
            }
        }
        Expr::Paren { inner, .. } => scan_expr(inner, signals),
        _ => {}
    }
}

fn bridge_to_json(bridge: &DimBridge) -> JsonVal {
    JsonVal::obj_from([
        ("added_or_dropped", JsonVal::from(bridge.added_or_dropped)),
        ("direction", JsonVal::from(bridge.direction.as_str())),
        ("fidelity", JsonVal::from(bridge.fidelity.as_str())),
        ("from", JsonVal::from(bridge.from.as_str())),
        ("lossless", JsonVal::Bool(bridge.is_lossless())),
        ("name", JsonVal::from(bridge.name)),
        ("to", JsonVal::from(bridge.to.as_str())),
    ])
}

fn tool_arc_workload(
    root: &Path,
    args: &BTreeMap<String, JsonVal>,
) -> Result<ToolOutput, RpcError> {
    reject_unknown(args, &["source", "path"])?;
    let (file_label, source) = resolve_input(root, args)?;
    let parsed = parse(&source);
    if !parsed.errors.is_empty() {
        let errors: Vec<JsonVal> = parsed
            .errors
            .iter()
            .map(|err| {
                let (line, col) = err.span.line_col(&source);
                JsonVal::obj_from([
                    ("code", JsonVal::from("E_PARSE")),
                    ("col", JsonVal::Int(i64::from(col))),
                    ("line", JsonVal::Int(i64::from(line))),
                    ("message", JsonVal::Str(err.message.clone())),
                ])
            })
            .collect();
        let body = JsonVal::obj_from([
            ("errors", JsonVal::Arr(errors)),
            ("file", JsonVal::Str(file_label)),
            ("ok", JsonVal::Bool(false)),
        ]);
        return ToolOutput::err(body);
    }

    let (profile, signals) = classify_file(&parsed.file);
    let bridges: Vec<JsonVal> = profile.bridges.iter().map(bridge_to_json).collect();
    let body = JsonVal::obj_from([
        ("bridges", JsonVal::Arr(bridges)),
        ("file", JsonVal::Str(file_label)),
        ("has_lossy_bridge", JsonVal::Bool(profile.has_lossy_bridge())),
        (
            "is_cross_dimensional",
            JsonVal::Bool(profile.is_cross_dimensional()),
        ),
        (
            "is_pure_2d_or_below",
            JsonVal::Bool(profile.is_pure_2d_or_below()),
        ),
        ("max_dim", JsonVal::from(profile.max_dim.as_str())),
        ("max_dim_label", JsonVal::from(profile.max_dim.label())),
        (
            "max_dim_rank",
            JsonVal::Int(i64::from(profile.max_dim.as_u8())),
        ),
        ("ok", JsonVal::Bool(true)),
        ("primary_dim", JsonVal::from(profile.primary_dim.as_str())),
        (
            "primary_dim_label",
            JsonVal::from(profile.primary_dim.label()),
        ),
        (
            "primary_dim_rank",
            JsonVal::Int(i64::from(profile.primary_dim.as_u8())),
        ),
        ("requires_3d", JsonVal::Bool(profile.requires_3d())),
        ("requires_4d", JsonVal::Bool(profile.requires_4d())),
        (
            "signals",
            JsonVal::Arr(signals.into_iter().map(JsonVal::from).collect()),
        ),
    ]);
    ToolOutput::ok(body)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use super::tool_arc_workload;
    use crate::json::JsonVal;

    fn check(ok: bool, msg: &str) -> Result<(), String> {
        if ok { Ok(()) } else { Err(msg.to_owned()) }
    }

    fn run(src: &str) -> Result<JsonVal, String> {
        let mut args = BTreeMap::new();
        args.insert("source".to_owned(), JsonVal::from(src));
        let out = tool_arc_workload(Path::new("."), &args).map_err(|e| e.message)?;
        check(!out.is_error, "expected ok workload output")?;
        Ok(out.structured)
    }

    #[test]
    fn workload_classifies_dim0_to_dim4_and_bridges() -> Result<(), String> {
        let d0 = run("arcl 0.1.0\npub fn double(x: Length) -> Length { 2 * x }\n")?;
        check(d0.get_str("primary_dim") == Some("Dim0"), "dim0 primary")?;
        check(d0.get_bool("is_pure_2d_or_below") == Some(true), "dim0 <= 2d")?;

        let d1 = run(
            "arcl 0.1.0\npub part Shaft() {\n    solve d: Length in 10 mm..50 mm\n    eq d == 20 mm\n}\n",
        )?;
        check(d1.get_str("primary_dim") == Some("Dim1"), "dim1 primary")?;
        check(d1.get_bool("is_pure_2d_or_below") == Some(true), "dim1 <= 2d")?;

        let d2 = run("arcl 0.1.0\nuse std.paper.sheet.{Cad}\npub part Drawing() {}\n")?;
        check(d2.get_str("primary_dim") == Some("Dim2"), "dim2 primary")?;
        check(d2.get_str("max_dim") == Some("Dim2"), "dim2 max")?;
        check(d2.get_bool("is_pure_2d_or_below") == Some(true), "dim2 <= 2d")?;
        check(d2.get_bool("is_cross_dimensional") == Some(false), "pure dim2")?;

        let lift23 = run(
            "arcl 0.1.0\nuse std.paper.sheet.{Cad}\nuse std.mcad.shape.{Cylinder}\npub part Valve() {}\n",
        )?;
        check(lift23.get_str("primary_dim") == Some("Dim2"), "lift23 primary")?;
        check(lift23.get_str("max_dim") == Some("Dim3"), "lift23 max")?;
        check(
            lift23.get_bool("is_pure_2d_or_below") == Some(false),
            "lift23 > 2d",
        )?;
        check(
            lift23.get_bool("is_cross_dimensional") == Some(true),
            "lift23 cross dim",
        )?;
        let bridges = lift23.get_arr("bridges").unwrap_or(&[]);
        check(
            bridges
                .iter()
                .any(|b| b.get_str("name") == Some("paper_to_solid")),
            "paper_to_solid bridge",
        )?;

        let lift34 = run(
            "arcl 0.1.0\nuse std.mcad.shape.{Cylinder}\nuse std.physics.contact.{Body}\npub part Arm() {}\n",
        )?;
        check(lift34.get_str("primary_dim") == Some("Dim3"), "lift34 primary")?;
        check(lift34.get_str("max_dim") == Some("Dim4"), "lift34 max")?;
        check(lift34.get_bool("requires_4d") == Some(true), "lift34 requires 4d")?;

        let mut bad_args = BTreeMap::new();
        bad_args.insert("source".to_owned(), JsonVal::from("arcl 0.1.0\npub part {\n"));
        let bad = tool_arc_workload(Path::new("."), &bad_args).map_err(|e| e.message)?;
        check(bad.is_error, "parse error returns tool error")?;
        Ok(())
    }
}
