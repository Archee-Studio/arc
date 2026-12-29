#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CadHintDoc {
    pub key: &'static str,
    pub standard: &'static str,
    pub value_type: &'static str,
    pub summary: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StdModuleDoc {
    pub path: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
}

pub const CAD_HINTS: &[CadHintDoc] = &[
    CadHintDoc {
        key: "circles",
        standard: "ISO 2203",
        value_type: "List<Length>",
        summary: "Reference, pitch, or root circle diameters drawn on toothed gears.",
    },
    CadHintDoc {
        key: "hatch",
        standard: "ISO 128-40",
        value_type: "Bool",
        summary: "Overrides section hatching (for example unhatched gears or hatched seals per DIN 3760).",
    },
    CadHintDoc {
        key: "hex",
        standard: "ISO 4014",
        value_type: "Length | Hex",
        summary: "Hexagonal head or nut across-flats width for chamfered fastener projection.",
    },
    CadHintDoc {
        key: "hex_both",
        standard: "ISO 4014",
        value_type: "Bool",
        summary: "Draws double-chamfered hexagonal faces on both ends of a nut or head.",
    },
    CadHintDoc {
        key: "kind",
        standard: "ISO 128-40",
        value_type: "String",
        summary: "Part drafting class (part, fastener, bearing, toothed, worm, washer, seal, pin, key, turned, cast).",
    },
    CadHintDoc {
        key: "knurl",
        standard: "DIN 82",
        value_type: "String",
        summary: "Knurled surface hatch convention (straight or diamond).",
    },
    CadHintDoc {
        key: "media",
        standard: "DIN 3760",
        value_type: "List<Medium>",
        summary: "Sealed housing fluid or oil level bands with kind, low, high, and views.",
    },
    CadHintDoc {
        key: "open",
        standard: "ISO 128-40",
        value_type: "List<Breakout>",
        summary: "Local breakout cutaway polygons specifying of, view, polygon, slice, exclude, and mode.",
    },
    CadHintDoc {
        key: "rolling",
        standard: "ISO 8826",
        value_type: "String | Rolling",
        summary: "Simplified rolling-element bearing representation (ball, roller, taper, needle, thrust).",
    },
    CadHintDoc {
        key: "scale",
        standard: "ISO 5455",
        value_type: "String | Rational",
        summary: "Drawing viewport scale ratio such as 1:2 or 2:1.",
    },
    CadHintDoc {
        key: "sheet",
        standard: "ISO 5457",
        value_type: "Sheet",
        summary: "Root drawing sheet specification with size, scale, standard, language, and views.",
    },
    CadHintDoc {
        key: "slant",
        standard: "ISO 2203",
        value_type: "Angle",
        summary: "Helix slant angle for helical gear or worm schematic tooth lines.",
    },
    CadHintDoc {
        key: "slope",
        standard: "ISO 8826",
        value_type: "Angle",
        summary: "Raceway cone taper angle for tapered roller bearing symbols.",
    },
    CadHintDoc {
        key: "split",
        standard: "DIN 127",
        value_type: "Bool",
        summary: "Marks a split-ring spring lock washer gap per DIN 127.",
    },
    CadHintDoc {
        key: "standard",
        standard: "ISO 128-40",
        value_type: "String",
        summary: "Drafting convention family (ISO, DIN, TCVN, GOST) for title block and decimal separator.",
    },
    CadHintDoc {
        key: "thread",
        standard: "ISO 6410-1",
        value_type: "String | Thread",
        summary: "Simplified screw-thread convention (for example M12x1.75 or Thread record).",
    },
    CadHintDoc {
        key: "throat",
        standard: "ISO 2203",
        value_type: "Length",
        summary: "Throat radius for enveloping worm gear schematic projection.",
    },
    CadHintDoc {
        key: "whole",
        standard: "ISO 128-40",
        value_type: "Bool",
        summary: "Keeps part unsectioned in cut views; propagates downward to descendant parts.",
    },
];

pub const STD_MCAD_MODULES: &[StdModuleDoc] = &[
    StdModuleDoc { path: "std/mcad/bearing", name: "bearing", summary: "Rolling bearings (deep groove, angular contact, tapered, cylindrical)." },
    StdModuleDoc { path: "std/mcad/belt", name: "belt", summary: "V-belts and synchronous timing belts." },
    StdModuleDoc { path: "std/mcad/bolt", name: "bolt", summary: "Metric hex and socket head bolts (M3..M36)." },
    StdModuleDoc { path: "std/mcad/chain", name: "chain", summary: "Roller chains and sprocket pitch geometry." },
    StdModuleDoc { path: "std/mcad/coupling", name: "coupling", summary: "Shaft couplings for torque transmission." },
    StdModuleDoc { path: "std/mcad/flange", name: "flange", summary: "Bolted pipe and structural flanges." },
    StdModuleDoc { path: "std/mcad/gear", name: "gear", summary: "Spur and helical involute gears." },
    StdModuleDoc { path: "std/mcad/hole", name: "hole", summary: "Round and tapped holes to join in a face." },
    StdModuleDoc { path: "std/mcad/locknut", name: "locknut", summary: "Bearing and shaft retention locknuts." },
    StdModuleDoc { path: "std/mcad/nut", name: "nut", summary: "Metric hex nuts (M3..M36)." },
    StdModuleDoc { path: "std/mcad/pin", name: "pin", summary: "Dowel, taper, and clevis locating pins." },
    StdModuleDoc { path: "std/mcad/retaining_ring", name: "retaining_ring", summary: "Internal and external circlips and retaining rings." },
    StdModuleDoc { path: "std/mcad/rolling", name: "rolling", summary: "Rolling bearings by number, with their solids and sheet entries." },
    StdModuleDoc { path: "std/mcad/seal", name: "seal", summary: "Radial rotary shaft seals and O-rings." },
    StdModuleDoc { path: "std/mcad/shape", name: "shape", summary: "Basic solids: cylinder, tube, cone, block, extrude, revolve, fillet, involute." },
    StdModuleDoc { path: "std/mcad/spline", name: "spline", summary: "Involute and straight-sided shaft splines." },
    StdModuleDoc { path: "std/mcad/spring", name: "spring", summary: "Helical compression, extension, and torsion springs." },
    StdModuleDoc { path: "std/mcad/washer", name: "washer", summary: "Plain and split spring lock washers (M3..M36)." },
    StdModuleDoc { path: "std/mcad/worm", name: "worm", summary: "Worm shafts and mating worm wheels." },
];

pub const STD_ROBOTICS_MODULES: &[StdModuleDoc] = &[
    StdModuleDoc { path: "std/robotics/actuator", name: "actuator", summary: "Integrated robotic joint actuators." },
    StdModuleDoc { path: "std/robotics/ballscrew", name: "ballscrew", summary: "Precision ball screws and preloaded nuts." },
    StdModuleDoc { path: "std/robotics/bldc", name: "bldc", summary: "Brushless DC motors and torque constants." },
    StdModuleDoc { path: "std/robotics/cycloidal", name: "cycloidal", summary: "Cycloidal pin-wheel speed reducers." },
    StdModuleDoc { path: "std/robotics/harmonic", name: "harmonic", summary: "Strain-wave harmonic gear reducers." },
    StdModuleDoc { path: "std/robotics/linear_rail", name: "linear_rail", summary: "Profiled linear guide rails and carriages." },
    StdModuleDoc { path: "std/robotics/tendon", name: "tendon", summary: "Cable and tendon drive transmissions." },
    StdModuleDoc { path: "std/robotics/wrist_flange", name: "wrist_flange", summary: "Standardized robot wrist tool flanges." },
];

pub const STD_PAPER_MODULES: &[StdModuleDoc] = &[
    StdModuleDoc { path: "std/paper/sheet", name: "sheet", summary: "Drawing sheets: views, sizes, marks, notes, tables and the title block." },
];

pub(crate) fn find_cad_hint(key: &str) -> Option<&'static CadHintDoc> {
    CAD_HINTS.iter().find(|h| h.key == key)
}

pub(crate) fn find_std_module(namespace: &str, name: &str) -> Option<&'static StdModuleDoc> {
    let catalog = match namespace {
        "mcad" => STD_MCAD_MODULES,
        "paper" => STD_PAPER_MODULES,
        "robotics" => STD_ROBOTICS_MODULES,
        _ => return None,
    };
    catalog.iter().find(|m| m.name == name)
}
