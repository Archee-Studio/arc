use crate::args::GlobalOpts;
use crate::error::DriveError;
use crate::render::{CliOutput, OutputFormat, json_escape};

const FULL_SKILL_MD: &str = include_str!("../../../../skills/arc/SKILL.md");

pub const SKILL_PAGE_NAMES: [&str; 8] = [
    "index", "part", "pipeline", "paper", "std", "solvers", "quick", "full",
];

const PAGE_INDEX: &str = concat!(
    "arc 0.2.0 - Build physical systems like an engineer: 2D first, 3D second, sim third.\n\n",
    "3-ALTITUDE WORKFLOW:\n",
    "  Altitude 1: PowerGraph -> std semantic ports (ports, HousingPort, BoltJoint, Rotational)\n",
    "  Altitude 2: arc check -> arc test (SI-8, lint, clashes, swept motion, assembly order)\n",
    "  Altitude 3: arc build --release --emit svg,dxf,dwg,pdf,png,step,stl,glb,bom,nc,cast,ir\n\n",
    "GATE COMMANDS:\n",
    "  arc check <FILE> && arc test <FILE> && arc build <FILE> --release --emit png,pdf,step\n\n",
    "SKILL PAGES (`arc guide <PAGE>`):\n",
    "  index     This overview (default)\n",
    "  part      Complete runnable part + drawing with every shape, join, and view input\n",
    "  pipeline  Exact L1-Paper -> L2-Solid -> L3-Verify discipline & exit gates\n",
    "  paper     2D drafting, datums, fits, sections, cutaways, DWG/DXF & --drawing-backend\n",
    "  std       Complete std/ module map + 4 norm packs (ISO/TCVN/ASME/IEC)\n",
    "  solvers   ProblemIr -> SolverRegistry -> VerificationCertificate (6 canonical forms)\n",
    "  quick     Compact syntax + CLI cheat card\n",
    "  full      Complete embedded skills/arc/SKILL.md document\n\n",
    "DISCOVERY:\n",
    "  Use `arc show <SYM>` for instant signature, defaults, ports, geometry flag, and docs.\n",
    "  Use `arc guide part` before modeling from scratch; reuse `std` parts first.\n",
);

const PAGE_PIPELINE: &str = concat!(
    "arc 0.2.0 Pipeline: 3-Altitude Workflow (L1-Paper -> L2-Solid -> L3-Verify)\n\n",
    "ALTITUDE 1: PowerGraph & Semantic Ports (`std/core/ports.arcl`)\n",
    "  Start from real power/load flow and connect parts through typed ports\n",
    "  (`Rotational`, `AxialLoad`, `Duct`, `ThermalFace`, `HousingPort`, `BoltJoint`).\n\n",
    "ALTITUDE 2: L1-Paper & L2-Solid (`arc check`, `arc test`)\n",
    "  1. Parse .arcl syntax, check SI-8 units, torque vs energy (rad^-1), affine temps, .air.\n",
    "  2. Lint engineering rules ARC-L003..ARC-L008 (0 errors required).\n",
    "  3. Draw 2D sheet and verify `lint_2d`: no frame spill, overlap, or leader crossing.\n",
    "  4. Verify watertight manifold solids, static clashes, swept motion clashes,\n",
    "     disassembly order, and seat conflicts via `arc test <FILE>`.\n\n",
    "ALTITUDE 3: L3-Verify & Manufacture (`arc test --fea`, `arc build --emit`)\n",
    "  Run tests, proofs, and strength checks (unrun checks report `not run`, never `pass`).\n",
    "  Emit artifacts: `step`, `stl`, `glb`, `svg`, `dxf`, `dwg`, `pdf`, `png`, `bom`,\n",
    "  `nc` (turning CAM G-code + manifest), `cast` (wall/draft castability proof), `ir`.\n",
);

const PAGE_PAPER: &str = concat!(
    "arc 0.2.0 2D Paper & Drafting (`std.paper.sheet` + DWG/DXF)\n\n",
    "AUTHORING CHECKLIST (`use std.paper.sheet`):\n",
    "  1. Declare `Cad { sheet, scale, standard, language, views, title, tables, notes }`.\n",
    "  2. Pin datums, GD&T, and roughness with `Mark { datum, tolerance, value, to, ra, face }`.\n",
    "  3. Specify ISO fits with `@` and dated `per`: `40 mm @ H7/k6 per \"ISO 286-2:2010#Table-1\"`.\n",
    "  4. Add sections & cutaways with `Open`, `Split`, and enlargements with `Detail`.\n",
    "  5. Keep zero overlap across views, dimensions, callouts, and parts.\n",
    "  6. Verify sheet loading and `lint_2d` notes via `arc build <FILE> --release --emit svg`.\n\n",
    "OUTPUT & SWITCHABLE DRAWING BACKEND (`ARC_DRAWING_BACKEND`):\n",
    "  arc build <FILE> --emit svg,dxf,dwg,pdf,png [--drawing-backend builtin|cadaver|auto]\n",
    "  arc build <FILE> --into out.dwg [--drawing-backend builtin|cadaver|auto]\n",
    "  `builtin` writes ASCII DXF in Rust and delegates DWG/binary DXF to cadaver; `cadaver` uses the linked engine when built with its feature, otherwise the CLI.\n",
    "  Select backend per command with `--drawing-backend` or globally via `ARC_DRAWING_BACKEND`.\n",
);

const PAGE_STD: &str = concat!(
    "arc 0.2.0 First-Principles `std/` (5 Domains) + 4 Norm Packs\n\n",
    "1. core:\n",
    "   std/core/{budget,dimension,norm,ports,reliability,safety,solver}.arcl\n",
    "2. env:\n",
    "   std/env/{ambient,code,fluid,shop}.arcl\n",
    "3. mcad:\n",
    "   std/mcad/{fittings,hardware,material,mechanisms,mesh,semantic_mates,shape,tolerance}.arcl\n",
    "   std/mcad/bearings/{bearing,rolling}.arcl\n",
    "   std/mcad/drives/{belt,bevel,chain,coupling,elastic_coupling,flange,gear,planetary,worm}.arcl\n",
    "   std/mcad/fasteners/{bolt,hole,key,locknut,nut,pin,retaining_ring,spline,spring,washer}.arcl\n",
    "   std/mcad/seals/{seal}.arcl\n",
    "4. cam:\n",
    "   std/cam/{casting,metrology,process}.arcl\n",
    "5. paper & sim:\n",
    "   std/paper.arcl\n",
    "   std/paper/{drafting,sheet}.arcl\n",
    "   std/sim.arcl\n\n",
    "NORM PACKS (std/norms/):\n",
    "   std/norms/iso/{bearings,din7190,din743,drafting,drives_springs,fasteners,fits,fluid_power,gdt,gears,gears_6336,iso,machine_safety,materials,seals_o_rings,shafts_splines,thermal,vdi2230,welds_joints}.arcl\n",
    "   std/norms/tcvn/{bridges,cranes_conveyors,drafting_3821,electrical_qcvn,qcvn_safety,steel_5575,tcvn,welds_castings}.arcl\n",
    "   std/norms/asme/{asme,bpvc_viii,bridges,fits_b4,piping_b31,shafts_keys_b17,springs_welds,threads_b1,y14_5_gdt}.arcl\n",
    "   std/norms/iec/{batteries_sensors,emc,enclosure_ip,insulation,machine_safety,power_motors}.arcl\n\n",
    "DISCOVERY: run `arc show <SYMBOL>` for exact inputs, defaults, ports, geometry, and docs.\n",
);

const PAGE_SOLVERS: &str = concat!(
    "arc 0.2.0 Solver Architecture: ProblemIr -> SolverRegistry -> VerificationCertificate\n\n",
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
    "Arc 0.2.0 Quick Cheat Card\n",
    "Rules:    require c after a header, in a body, or after a type; `result` names the output\n",
    "SI-8:     40 mm | 28 MPa | 42 kg/s | 3351 rad/s | 90 K | 2450 Nm (J/rad != J)\n",
    "Tol/Fit:  40 mm +- 0.05 mm | 40 mm @ H7/k6 per \"ISO 286-2:2010#Table-1\"\n",
    "Origins:  per \"who says so\" | per \"BODY CODE:YEAR#CL\" | no per = no source\n",
    "Verbs:    join a in b { ... } | join self.inlet, self.outlet\n",
    "Unknown:  d: Length in 24 mm..=80 mm  +  require lhs == rhs  (ARC-L006 if unused)\n",
    "Layers:   part P() needs { FluidEnv } reads FluidEnv.density; provide { Water20C } { P() }\n",
    "Discover: arc show <SYM> [--sig] [--ports] [--docs] [--provenance]\n",
    "CLI:      arc check <FILE> | arc test <FILE> [--fea] | arc build <FILE> --release\n",
    "          arc build <FILE> --emit svg,dxf,dwg,pdf,png,step,stl,glb,bom,nc,cast,ir\n",
    "          arc build <FILE> --drawing-backend builtin|cadaver|auto\n",
    "          arc guide [index|part|pipeline|paper|std|solvers|quick|full]\n",
);

#[must_use]
pub fn skill_page(page: Option<&str>) -> Option<(&'static str, &'static str)> {
    match page.unwrap_or("index") {
        "index" | "list" => Some(("index", PAGE_INDEX)),
        "part" => crate::guide::guide_topic(Some("part")).ok().map(|text| ("part", text)),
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
            "unknown guide topic `{bad}` (run `arc guide list`)"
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
        let std_text = skill_page(Some("std")).map_or("", |(_, text)| text);
        for module in [
            "std/core/",
            "safety",
            "gears_6336",
            "din743",
            "din7190",
            "vdi2230",
            "welds_joints",
            "thermal",
            "bearings",
            "casting",
            "metrology",
        ] {
            assert!(std_text.contains(module), "missing `{module}` in std page");
        }
        let quick_text = skill_page(Some("quick")).map_or("", |(_, text)| text);
        assert!(quick_text.contains("nc,cast"));
        assert!(quick_text.contains("arc show"));
        let index_text = skill_page(Some("index")).map_or("", |(_, text)| text);
        assert!(index_text.contains("arc 0.2.0"));
        assert!(index_text.contains("3-ALTITUDE"));
        assert_eq!(skill_page(None).map(|(k, _)| k), Some("index"));
        assert_eq!(skill_page(Some("nope")), None);
    }
}
