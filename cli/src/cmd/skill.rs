use crate::args::{Command, GlobalOpts};
use crate::error::DriveError;
use crate::render::{CliOutput, OutputFormat, json_escape};

const FULL_SKILL_MD: &str = include_str!("../../../skills/arc/SKILL.md");

pub const SKILL_PAGE_NAMES: [&str; 7] = [
    "index", "pipeline", "paper", "std", "solvers", "quick", "full",
];

pub(crate) fn parse_skill(args: &[String]) -> Result<Command, DriveError> {
    let mut page = None;
    let mut after_dd = false;
    for arg in args {
        if !after_dd && arg == "--" {
            after_dd = true;
        } else if !after_dd && arg.starts_with('-') {
            return Err(DriveError::Usage(format!(
                "unknown flag `{arg}` for `skill`"
            )));
        } else if page.is_none() {
            page = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!(
                "unexpected positional `{arg}` for `skill`"
            )));
        }
    }
    Ok(Command::Skill { page })
}

#[must_use]
pub fn skill_page(page: Option<&str>) -> Option<(&'static str, &'static str)> {
    match page.unwrap_or("index") {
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

pub fn cmd_skill(page: Option<&str>, global: &GlobalOpts) -> Result<CliOutput, DriveError> {
    let Some((canon, text)) = skill_page(page) else {
        let bad = page.unwrap_or("index");
        return Err(DriveError::Usage(format!(
            "unknown skill page `{bad}` (expected index|pipeline|paper|std|solvers|quick|full)"
        )));
    };
    if global.format == OutputFormat::Json {
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"page\":{},\"text\":{}}}\n",
            json_escape(canon),
            json_escape(text)
        )));
    }
    Ok(CliOutput::ok(text.to_owned()))
}

const PAGE_INDEX: &str = concat!(
    "arc 0.1.0 - Build physical systems like an engineer: 2D first, 3D second, sim third.\n\n",
    "THE PIPELINE:\n",
    "  Stage 1: 2D Paper & Datums   parse, SI-8 check, lint (0 errors), sheet, fits, zero overlap\n",
    "  Stage 2: 3D Solid Lift       B-Rep, manifold mesh quality, clash, motion, assembly order\n",
    "  Stage 3: Sim & Manufacturing ProblemIr -> SolverRegistry -> cert, proofs, CAM/DWG/STEP/URDF\n\n",
    "GATE COMMAND:\n",
    "  arc gate <FILE> [--stage paper|solid|verify|all] [--json]\n\n",
    "SKILL PAGES (`arc skill <PAGE>` or `arc --skill <PAGE>`):\n",
    "  index     This overview (default)\n",
    "  pipeline  Exact L1-Paper -> L2-Solid -> L3-Verify discipline & exit gates\n",
    "  paper     2D drafting, datums, fits, sections, cutaways, DWG/DXF & --drawing-backend\n",
    "  std       10-domain first-principles std/ map + 5 norm packs (ISO/TCVN/ASME/IEC/IPC)\n",
    "  solvers   ProblemIr -> SolverRegistry -> VerificationCertificate (6 canonical forms)\n",
    "  quick     Compact 35-line syntax + CLI cheat card\n",
    "  full      Complete embedded skills/arc/SKILL.md document\n\n",
    "RULE #1 FOR AGENTS:\n",
    "  Never jump straight to 3D or FEA on an unchecked drawing. Run `arc gate <FILE>`\n",
    "  after edits; fix Stage 1 before Stage 2, and Stage 2 before Stage 3.\n",
);

const PAGE_PIPELINE: &str = concat!(
    "arc 0.1.0 Pipeline: L1-Paper -> L2-Solid -> L3-Verify\n\n",
    "STAGE 1: L1-Paper (`--stage paper`)\n",
    "  1. Parse .arcl 0.1.0 syntax (header, balanced declarations, spans).\n",
    "  2. Check SI-8 units, torque vs energy (rad^-1), affine temps, ports, lower .air.\n",
    "  3. Lint engineering rules ARC-L001..ARC-L008 (0 errors required).\n",
    "  4. If drawable (`std.paper.*` or `std.mcad.shape.*`), load model & draw 2D sheet;\n",
    "     report sheet notes and flag overlaps (`take the same space`).\n",
    "  Gate: stop before Stage 2 if parse, SI-8 check, lint, or sheet load fails.\n\n",
    "STAGE 2: L2-Solid (`--stage solid`)\n",
    "  Runs Stage 1 first, then:\n",
    "  1. Lift 2D datum-defined geometry to 3D B-Rep / watertight manifold meshes.\n",
    "  2. Check static body interference (clashes) and duplicate placements.\n",
    "  3. Sweep kinematic joints for motion clashes across sampled poses.\n",
    "  4. Solve disassembly / assembly order (flag blocked bodies) and seat offsets.\n",
    "  Gate: stop before Stage 3 if any clash, motion clash, blocked body, or seat conflict occurs.\n\n",
    "STAGE 3: L3-Verify (`--stage verify`, default `all` runs 1 -> 2 -> 3)\n",
    "  Runs Stages 1 and 2 first, then:\n",
    "  1. Static FEA / simulation check (`arc verify --fea`: peak stress, deflection, yield SF).\n",
    "  2. Executable `test` blocks and `invariant` checks (`arc test`).\n",
    "  3. Interval B&B proof obligations (`arc prove`, optional `--export-lean DIR`).\n",
    "  4. Emit verified manufacturing artifacts (`arc build --emit step,dxf,gcode,urdf,bom`).\n\n",
    "RELEASE STRICTNESS:\n",
    "  Add `--strict-release` on `check`/`lint` and `--strict-assumptions` on `prove`\n",
    "  to reject `assumed` (ARC-L002) and undated `per` citations (ARC-L003).\n",
);

const PAGE_PAPER: &str = concat!(
    "arc 0.1.0 2D Paper & Drafting (`std.paper.sheet` + DWG/DXF)\n\n",
    "WHY PAPER FIRST:\n",
    "  Human engineers lock envelope dimensions, datums, fits, tolerances, sections,\n",
    "  and surface finish on a 2D sheet before lifting to 3D solids. A sheet bug is\n",
    "  cheaper to catch in Stage 1 than after meshing or machining.\n\n",
    "AUTHORING CHECKLIST (`use std.paper.sheet`):\n",
    "  1. Declare `Cad { sheet, scale, standard, language, views, title, tables, notes }`.\n",
    "  2. Pin datums, GD&T, and roughness with `Mark { datum, tolerance, value, to, ra, face }`.\n",
    "  3. Specify ISO fits with `@` and dated `per`: `40 mm @ H7/k6 per \"ISO 286-2:2010#Table-1\"`.\n",
    "  4. Add sections & cutaways with `Open { of, mode, view, at, slice, exclude }` and `Split`.\n",
    "  5. Enlarge dense regions with `Detail { of, view, r, scale }`.\n",
    "  6. Keep zero overlap across views, dimensions, callouts, and parts.\n",
    "  7. Verify sheet loading and notes via `arc gate <FILE> --stage paper`.\n\n",
    "OUTPUT & SWITCHABLE DRAWING BACKEND (`ARC_DRAWING_BACKEND`):\n",
    "  arc build <FILE> --emit svg,dxf,dwg,pdf,png [--drawing-backend builtin|cadaver|auto]\n",
    "  arc export <FILE> --format dwg|dxf -o out.dwg [--drawing-backend builtin|cadaver|auto]\n",
    "  `builtin` uses the in-process Rust DXF/DWG backend; `cadaver` invokes the `cadaver` CLI.\n",
    "  Inspect layers, dimensions, sections, cutaways, and title blocks for zero-overlap\n",
    "  2D drafting before 3D extrusion or CAM toolpaths.\n\n",
    "CROSS-CHECK:\n",
    "  Compare sheet revisions with `arc diff <OLD.arcl> <NEW.arcl> --strict`.\n",
    "  Exit code 3 flags breaking BOM or tolerance changes.\n",
);

const PAGE_STD: &str = concat!(
    "arc 0.1.0 First-Principles `std/` (10 Domains) + 5 Norm Packs\n\n",
    "10 `std/` DOMAINS:\n",
    "  1. core      std/core/{ports,norm,budget,reliability,solver}.arcl\n",
    "               SI-8 ports, GD&T/fit traits, SolverForm, VerificationPolicy\n",
    "  2. control   std/control/feedback.arcl\n",
    "               Feedback loops, stability margins, control contracts\n",
    "  3. physics   std/physics/{body,cloth,contact,electromag,field,fluid,thermal,waves}.arcl\n",
    "               Universal conservation laws & continuum constitutive specs\n",
    "  4. math      std/math/{mechanics,fluid,elec,opt}.arcl\n",
    "               Tip speed, hoop stress, shaft shear, Reynolds, Ohm, buck, opt\n",
    "  5. mcad      std/mcad/{shape,material,mesh,tolerance}.arcl +\n",
    "               {bearings,drives,fasteners,seals}/\n",
    "  6. ecad      std/ecad/{circuit,pcb}.arcl\n",
    "               Lumped KCL/KVL/Ohm/Joule, Rail/SignalBus, PCB stackup & DRC\n",
    "  7. robotics  std/robotics/{kinematics,safety}.arcl + {actuators,drives}/\n",
    "               SE(3) frames, cycloidal/harmonic/tendon drives, ISO/TS 15066\n",
    "  8. cam       std/cam/process.arcl\n",
    "               Machining setups, tools, feeds, speeds, G-code process specs\n",
    "  9. bim       std/bim/structure.arcl\n",
    "               Structural members, grids, envelopes, civil load paths\n",
    " 10. paper     std/paper/sheet.arcl\n",
    "               Cad, Title, Table, Row, Dim, Mark, Detail, Open, Medium, Split\n\n",
    "ENVIRONMENT LAYERS (`needs` / `provide`):\n",
    "  std/env/{ambient,fluid,shop,code}.arcl (EarthSeaLevel, Water20C, Cnc5Axis, codes)\n\n",
    "5 FIRST-CLASS NORM PACKS (`pkg/norms/`, 50 `.arcl` files, crosswalked):\n",
    "  ISO   ISO, ISO/TS, ISO/TR   (fits, GD&T, bearings, gears, fasteners, robotics)\n",
    "  TCVN  TCVN, QCVN            (drafting 3821, steel 5575, welds, safety, bridges)\n",
    "  ASME  ASME                  (Y14.5 GD&T, B4 fits, B1 threads, BPVC VIII, B31)\n",
    "  IEC   IEC                   (motors, IP enclosures, insulation, EMC, safety)\n",
    "  IPC   IPC                   (trace ampacity, clearance, land patterns, flex)\n\n",
    "Discover exact signatures in `skills/arc/{std,pkg,kits}.sig` or `arc show --sig <SYM>`.\n",
);

const PAGE_SOLVERS: &str = concat!(
    "arc 0.1.0 Solver Architecture: ProblemIr -> SolverRegistry -> VerificationCertificate\n\n",
    "CORE PRINCIPLE:\n",
    "  Decouple WHAT equation is solved from WHO solves it. Any research or external solver,\n",
    "  AI surrogate, GPU kernel, or external CAE binary sits behind `SolverBackend`.\n\n",
    "FLOW:\n",
    "  ProblemIr (canonical bytes + BLAKE3 digest)\n",
    "    -> SolverRegistry::solve_verified(&problem)\n",
    "    -> CandidateSolution (from AI / GPU / research or external solvers / classical)\n",
    "    -> verify_candidate(&problem, &candidate)  [independent residual & conservation check]\n",
    "    -> VerificationCertificate (BLAKE3 sealed, domain: arc.physics.cert.0.1.0)\n\n",
    "6 CANONICAL FORMS (`ProblemForm` in pkg/sim/src/solver_ir.rs & std/core/solver.arcl):\n",
    "  1. Algebraic         Nonlinear / linear algebraic root & balance systems\n",
    "  2. Elliptic          SPD / PDE equilibrium (built-in fallback: `arc.builtin.pcg`)\n",
    "  3. Eigen             Modal / buckling eigenvalue problems\n",
    "  4. DynamicsContact   Time-stepping ODE/DAE, XPBD, and contact constraints\n",
    "  5. ConservationFlow  Effort-flow network conservation (fluid, thermal, elec)\n",
    "  6. ProofOpt          Interval B&B proofs & constrained optimization\n\n",
    "ZERO-TRUST AI / RESEARCH OR EXTERNAL SOLVERS & AUTOMATIC FALLBACK:\n",
    "  - External/ML backends return `CandidateSolution` with `trusted: false`.\n",
    "  - `verify_candidate` recomputes true residual & conservation error against `tolerance`.\n",
    "  - If a candidate fails or errors, its kind is recorded in `rejected_solvers` and\n",
    "    `SolverRegistry` falls through automatically to the next backend (classical fallback),\n",
    "    setting `used_fallback: true` on `VerifiedSolveReport`.\n",
    "  - Wire format: `arc.solver_wire.v1`.\n",
);

const PAGE_QUICK: &str = concat!(
    "arcl 0.1.0 Quick Cheat Card\n",
    "Header:   arcl 0.1.0  (required; ARC-L001)\n",
    "SI-8:     40 mm | 28 MPa | 42 kg/s | 3351 rad/s | 90 K | 2450 Nm (J/rad != J)\n",
    "Torque:   0.5 * d * omega / (1 rad)  |  shear: 16 * tau * (1 rad) / (pi * d^3)\n",
    "Temp:     20 degC - 10 degC -> K     |  never add degC + degC\n",
    "Tol/Fit:  40 mm +- 0.05 mm | 40 mm (+0.025 / -0.000 mm)\n",
    "          40 mm @ H7/k6 per \"ISO 286-2:2010#Table-1\"\n",
    "Origins:  given \"...\" | measured \"...\" | assumed \"...\" (ARC-L002) | per \"BODY:YEAR#CL\"\n",
    "Verbs:    join a in b { ... }   (space/kinematics)\n",
    "          connect a -> b        (effort-flow conservation)\n",
    "          rel coaxial(a, b)     (geometric/GD&T predicate)\n",
    "Solve:    solve d: Length in 24 mm..=80 mm  +  eq lhs == rhs  (ARC-L006 if unused)\n",
    "Types:    pub type Wall = Length where self >= 2.0 mm\n",
    "Enums:    .MechanicalFace (leading-dot variant inference)\n",
    "Fn:       pub fn f(x: Length) -> Length { x }  (implicit return, no `return`)\n",
    "Spread:   Inducer { tip_dia: 124 mm, ..base }  (immutable update)\n",
    "Layers:   needs { FluidEnv }  +  provide { Water20C } { ... }\n",
    "Lists:    newline-separated multi-line blocks, no trailing commas\n",
    "Docs:     doc comments surfaced by `arc show --docs <SYM>`\n",
    "PIPELINE CLI:\n",
    "  arc skill [index|pipeline|paper|std|solvers|quick|full]   (alias: arc --skill [PAGE])\n",
    "  arc gate <FILE> [--stage paper|solid|verify|all] [--json]\n",
    "  arc check <FILE> [--strict-release] [--package-check] [--explain CODE]\n",
    "  arc lint <FILE> [--strict-release] [--ratchet FILE]\n",
    "  arc fmt [--check] <FILE>\n",
    "  arc test <FILE> [--filter STR] [--seed N] [--replay TOKEN] [-x]\n",
    "  arc prove <FILE> [--export-lean DIR] [--strict-assumptions]\n",
    "  arc verify <FILE> [--fea] [--steps N] [--clearance-mm X] [--max-bodies N]\n",
    "  arc build <FILE> --emit svg,dxf,dwg,pdf,png,step,stl,glb,gcode,urdf,bom,ir\n",
    "  arc build <FILE> --drawing-backend builtin|cadaver|auto\n",
    "  arc diff <BEFORE.arcl> <AFTER.arcl> [--strict] [--json]\n",
    "  arc import <FILE> [-o OUT.arcl] [--dry-run] [--report]\n",
    "  arc export <FILE> --format EXT [-o OUT] [--in-place]\n",
    "  arc map [--deps] [--ports] [--assumptions] | arc show [--sig] [--ports] <SYM>\n",
    "  arc guide [cli|syntax|units|formats|per|list]\n",
    "Exit codes: 0 ok | 1 gate/check/lint/test/proof/verify fail | 2 usage/IO | 3 strict diff\n",
);

#[cfg(test)]
mod tests {
    use super::{SKILL_PAGE_NAMES, skill_page};

    #[test]
    fn all_named_pages_resolve() {
        for name in SKILL_PAGE_NAMES {
            assert_eq!(skill_page(Some(name)).map(|(k, _)| k), Some(name));
        }
        let full_text = skill_page(Some("full")).map_or("", |(_, text)| text);
        assert!(full_text.contains("std/core") && full_text.contains("dimension"));
        assert_eq!(skill_page(None).map(|(k, _)| k), Some("index"));
        assert_eq!(skill_page(Some("nope")), None);
    }
}
