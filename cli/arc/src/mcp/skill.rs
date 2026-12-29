use std::collections::BTreeMap;

use crate::mcp::analysis::reject_unknown;
use crate::mcp::error::{McpError, RpcError};
use crate::mcp::json::JsonVal;
use crate::mcp::protocol::{McpServer, ToolDef, ToolOutput};

const FULL_SKILL_MD: &str = include_str!("../../../../skills/arc/SKILL.md");

pub const SKILL_PAGE_NAMES: [&str; 7] = [
    "index", "pipeline", "paper", "std", "solvers", "quick", "full",
];

const PAGE_INDEX: &str = concat!(
    "arc 0.1.0 - Build physical systems like an engineer: 2D first, 3D second, sim third.\n\n",
    "THE PIPELINE:\n",
    "  Stage 1: 2D Paper & Datums   parse, SI-8 check, lint (0 errors), sheet, lint_2d report\n",
    "  Stage 2: 3D Solid Lift       B-Rep, manifold mesh quality, clash, motion, assembly order\n",
    "  Stage 3: Sim & Manufacturing ProblemIr -> SolverRegistry -> cert, proofs, CAM/DWG/STEP/URDF\n\n",
    "GATE COMMAND:\n",
    "  arc gate <FILE> [--stage paper|solid|verify|all] [--json]\n\n",
    "SKILL PAGES (`arc skill <PAGE>` or `arc_skill` MCP tool):\n",
    "  index     This overview (default)\n",
    "  pipeline  Exact L1-Paper -> L2-Solid -> L3-Verify discipline & exit gates\n",
    "  paper     2D drafting, datums, fits, sections, cutaways, DWG/DXF & --drawing-backend\n",
    "  std       11-domain first-principles std/ map + 5 norm packs (ISO/TCVN/ASME/IEC/IPC)\n",
    "  solvers   ProblemIr -> SolverRegistry -> VerificationCertificate (6 canonical forms)\n",
    "  quick     Compact syntax + CLI cheat card\n",
    "  full      Complete embedded skills/arc/SKILL.md document\n\n",
    "RULE #1 FOR AGENTS:\n",
    "  Never jump straight to 3D or FEA on an unchecked drawing. Run `arc gate <FILE>`\n",
    "  after edits; fix Stage 1 before Stage 2, and Stage 2 before Stage 3.\n",
);

const PAGE_PIPELINE: &str = concat!(
    "arc 0.1.0 Pipeline: L1-Paper -> L2-Solid -> L3-Verify\n\n",
    "STAGE 1: L1-Paper (`--stage paper`)\n",
    "  1. Parse .arcl syntax (balanced declarations, spans).\n",
    "  2. Check SI-8 units, torque vs energy (rad^-1), affine temps, ports, lower .air.\n",
    "  3. Lint engineering rules ARC-L002..ARC-L008 (0 errors required).\n",
    "  4. If drawable (`std.paper.*` or `std.mcad.shape.*`), load model, draw 2D sheet,\n",
    "     and report sheet notes plus `lint_2d` overlap findings.\n",
    "  Gate: stop before Stage 2 if parse, SI-8 check, lint, or sheet load fails.\n\n",
    "STAGE 2: L2-Solid (`--stage solid`)\n",
    "  Runs Stage 1 first, then checks watertight manifold solids, static clashes,\n",
    "  swept motion clashes, disassembly order, and seat conflicts.\n\n",
    "STAGE 3: L3-Verify (`--stage verify`, default `all` runs 1 -> 2 -> 3)\n",
    "  Runs Stages 1 and 2 first, then FEA (`arc verify --fea`), `arc test`, `arc prove`,\n",
    "  and artifact emit (`step`, `stl`, `glb`, `svg`, `dxf`, `dwg`, `pdf`, `png`, `gcode`, `urdf`).\n",
);

const PAGE_PAPER: &str = concat!(
    "arc 0.1.0 2D Paper & Drafting (`std.paper.sheet` + DWG/DXF)\n\n",
    "AUTHORING CHECKLIST (`use std.paper.sheet`):\n",
    "  1. Declare `Cad { sheet, scale, standard, language, views, title, tables, notes }`.\n",
    "  2. Pin datums, GD&T, and roughness with `Mark { datum, tolerance, value, to, ra, face }`.\n",
    "  3. Specify ISO fits with `@` and dated `per`: `40 mm @ H7/k6 per \"ISO 286-2:2010#Table-1\"`.\n",
    "  4. Add sections & cutaways with `Open`, `Split`, and enlargements with `Detail`.\n",
    "  5. Keep zero overlap across views, dimensions, callouts, and parts.\n",
    "  6. Verify sheet loading and `lint_2d` notes via `arc gate <FILE> --stage paper`.\n\n",
    "OUTPUT & SWITCHABLE DRAWING BACKEND (`ARC_DRAWING_BACKEND`):\n",
    "  arc build <FILE> --emit svg,dxf,dwg,pdf,png [--drawing-backend builtin|cadaver|auto]\n",
    "  arc export <FILE> --format dwg|dxf -o out.dwg [--drawing-backend builtin|cadaver|auto]\n",
    "  `builtin` uses the in-process Rust DXF/DWG backend; `cadaver` invokes the `cadaver` CLI.\n",
    "  Select backend per command with `--drawing-backend` or globally via `ARC_DRAWING_BACKEND`.\n",
);

const PAGE_STD: &str = concat!(
    "arc 0.1.0 First-Principles `std/` (11 Domains) + 5 Norm Packs\n\n",
    "11 `std/` DOMAINS:\n",
    "  1. core      std/core/{ports,norm,budget,reliability,solver,dimension}.arcl\n",
    "  2. env       std/env/{ambient,fluid,shop,code}.arcl\n",
    "  3. math      std/math/{mechanics,elec,opt}.arcl\n",
    "  4. physics   std/physics/{body,cloth,contact,electromag,field,fluid,thermal,waves}.arcl\n",
    "  5. control   std/control/feedback.arcl\n",
    "  6. mcad      std/mcad/{shape,material,mechanisms,mesh,tolerance}.arcl + {bearings,drives,fasteners,seals}/\n",
    "  7. ecad      std/ecad/{circuit,pcb}.arcl\n",
    "  8. robotics  std/robotics/{kinematics,safety}.arcl + {actuators,drives}/\n",
    "  9. cam       std/cam/process.arcl\n",
    " 10. bim       std/bim/structure.arcl\n",
    " 11. paper     std/paper/sheet.arcl\n\n",
    "Norm packs (std/norms/): ISO, TCVN, ASME, IEC, IPC\n",
);

const PAGE_SOLVERS: &str = concat!(
    "arc 0.1.0 Solver Architecture: ProblemIr -> SolverRegistry -> VerificationCertificate\n\n",
    "6 CANONICAL FORMS (`ProblemForm` / `std/core/solver.arcl`):\n",
    "  1. Algebraic         Nonlinear / linear algebraic root & balance systems\n",
    "  2. Elliptic          SPD / PDE equilibrium (built-in fallback: `arc.builtin.pcg`)\n",
    "  3. Eigen             Modal / buckling eigenvalue problems\n",
    "  4. DynamicsContact   Time-stepping ODE/DAE, XPBD, and contact constraints\n",
    "  5. ConservationFlow  Effort-flow network conservation (fluid, thermal, elec)\n",
    "  6. ProofOpt          Interval B&B proofs & constrained optimization\n\n",
    "Zero-trust backends (`trusted: false`) return candidates verified against residual &\n",
    "conservation tolerance before sealing BLAKE3 cert `arc.physics.cert.0.1.0`.\n",
);

const PAGE_QUICK: &str = concat!(
    "Arc Quick Cheat Card\n",
    "Rules:    require c after a header, in a body, or after a type; `result` names the output\n",
    "SI-8:     40 mm | 28 MPa | 42 kg/s | 3351 rad/s | 90 K | 2450 Nm (J/rad != J)\n",
    "Tol/Fit:  40 mm +- 0.05 mm | 40 mm @ H7/k6 per \"ISO 286-2:2010#Table-1\"\n",
    "Origins:  per given(\"...\") | per measured(\"...\") | per assumed(\"...\") (ARC-L002) | per \"BODY:YEAR#CL\"\n",
    "Verbs:    join a in b { ... } | join self.inlet, self.outlet\n",
    "Unknown:  d: Length in 24 mm..=80 mm  +  require lhs == rhs  (ARC-L006 if unused)\n",
    "Layers:   part P() needs { FluidEnv } reads FluidEnv.density; provide { Water20C } { P() }\n",
    "CLI:      arc gate <FILE> [--stage paper|solid|verify|all] [--json]\n",
    "          arc build <FILE> --emit svg,dxf,dwg,pdf,png,step,stl,glb,gcode,urdf,bom,ir\n",
    "          arc build <FILE> --drawing-backend builtin|cadaver|auto\n",
    "          arc skill [index|pipeline|paper|std|solvers|quick|full]\n",
);

pub(crate) fn register_skill_tools(server: &mut McpServer) -> Result<(), McpError> {
    server.register_tool(
        ToolDef {
            name: "arc_skill".to_owned(),
            description:
                "Return self-teaching Arc skill documentation page for agent onboarding"
                    .to_owned(),
            input_schema: schema_skill(),
        },
        tool_arc_skill,
    )
}

fn schema_skill() -> JsonVal {
    let page_enum = SKILL_PAGE_NAMES
        .into_iter()
        .map(JsonVal::from)
        .collect::<Vec<JsonVal>>();
    let page_prop = JsonVal::obj_from([
        ("enum", JsonVal::Arr(page_enum)),
        ("type", JsonVal::from("string")),
    ]);
    JsonVal::obj_from([
        ("additionalProperties", JsonVal::Bool(false)),
        ("properties", JsonVal::obj_from([("page", page_prop)])),
        ("type", JsonVal::from("object")),
    ])
}

#[must_use]
pub fn skill_page(page: Option<&str>) -> Option<(&'static str, &'static str)> {
    resolve_skill_page(page.unwrap_or("index"))
}

fn resolve_skill_page(page: &str) -> Option<(&'static str, &'static str)> {
    match page {
        "index" | "list" => Some(("index", PAGE_INDEX)),
        "pipeline" => Some(("pipeline", PAGE_PIPELINE)),
        "paper" => Some(("paper", PAGE_PAPER)),
        "std" => Some(("std", PAGE_STD)),
        "solvers" => Some(("solvers", PAGE_SOLVERS)),
        "quick" => Some(("quick", PAGE_QUICK)),
        "full" => Some(("full", FULL_SKILL_MD)),
        _ => None,
    }
}

fn pages_json() -> JsonVal {
    JsonVal::Arr(
        SKILL_PAGE_NAMES
            .into_iter()
            .map(JsonVal::from)
            .collect(),
    )
}

fn tool_arc_skill(args: &BTreeMap<String, JsonVal>) -> Result<ToolOutput, RpcError> {
    reject_unknown(args, &["page"])?;
    let requested = match args.get("page") {
        None | Some(JsonVal::Null) => "index",
        Some(JsonVal::Str(s)) => s.as_str(),
        Some(_) => {
            return Err(RpcError::invalid_params("argument 'page' must be a string"));
        }
    };
    let Some((canon, text)) = resolve_skill_page(requested) else {
        let body = JsonVal::obj_from([
            (
                "error",
                JsonVal::Str(format!(
                    "unknown skill page '{requested}' (expected index|pipeline|paper|std|solvers|quick|full)"
                )),
            ),
            ("ok", JsonVal::Bool(false)),
            ("pages", pages_json()),
        ]);
        return ToolOutput::err(body);
    };
    let body = JsonVal::obj_from([
        ("ok", JsonVal::Bool(true)),
        ("page", JsonVal::from(canon)),
        ("pages", pages_json()),
        ("text", JsonVal::from(text)),
    ]);
    ToolOutput::ok(body)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{SKILL_PAGE_NAMES, tool_arc_skill};
    use crate::mcp::json::JsonVal;

    fn check(ok: bool, msg: &str) -> Result<(), String> {
        if ok { Ok(()) } else { Err(msg.to_owned()) }
    }

    #[test]
    fn skill_returns_all_pages_and_rejects_unknown() -> Result<(), String> {
        let empty = BTreeMap::new();
        let default_out = tool_arc_skill(&empty).map_err(|e| e.message)?;
        check(!default_out.is_error, "default not error")?;
        check(
            default_out.structured.get_str("page") == Some("index"),
            "default page index",
        )?;
        for name in SKILL_PAGE_NAMES {
            let mut args = BTreeMap::new();
            args.insert("page".to_owned(), JsonVal::from(name));
            let out = tool_arc_skill(&args).map_err(|e| e.message)?;
            check(!out.is_error, "named page not error")?;
            check(
                out.structured.get_str("page") == Some(name),
                "canonical page name",
            )?;
            let text = out.structured.get_str("text").unwrap_or("");
            check(!text.is_empty(), "non-empty skill text")?;
        }
        let mut full_args = BTreeMap::new();
        full_args.insert("page".to_owned(), JsonVal::from("full"));
        let full = tool_arc_skill(&full_args).map_err(|e| e.message)?;
        let full_text = full.structured.get_str("text").unwrap_or("");
        check(
            full_text.contains("std/core") && full_text.contains("dimension"),
            "full skill includes dimension",
        )?;
        let mut bad_args = BTreeMap::new();
        bad_args.insert("page".to_owned(), JsonVal::from("unknown_page"));
        let bad = tool_arc_skill(&bad_args).map_err(|e| e.message)?;
        check(bad.is_error, "unknown page errors")?;
        check(bad.structured.get_bool("ok") == Some(false), "ok false")?;
        Ok(())
    }
}
