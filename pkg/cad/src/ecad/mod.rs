mod error;
mod ipc2581;
pub mod pcb;
pub mod schematic;
mod spice;

pub use error::EcadError;
pub use ipc2581::check::looks_ipc2581;
pub use ipc2581::{
    BomItem, IPC2581_DEFAULT_NORM_REF, Ipc2581Manifest, Ipc2581Summary, IpcLayer, LayerFunction,
    LayerPolarity, LayerSide, emit_ipc2581, write_ipc2581,
};
pub use schematic::kicad as kicad_sch;
pub use schematic::kicad::{emit_kicad_sch, write_kicad_sch};
pub use schematic::{
    ErcKind, ErcReport, ErcViolation, HierarchicalSheet, NetLabel, PcbComponentEntry, PcbNetEntry,
    PcbNetlist, Pin, PinDirection, PinRef, PowerRail, ResolvedNet, SchPoint, Schematic, SheetPin,
    Symbol, Wire, extract_nets, run_erc, to_pcb_netlist, to_spice_netlist,
};
pub use spice::eng_value::{format_eng_value, parse_eng_value};
pub use spice::ir::{
    Circuit, Component, ComponentKind, ECAD_SCHEMA_VERSION, check_component_units, is_ground_node,
    normalize_node, normalize_node_str, ohms_law_current, resistor_power,
};
pub use spice::mna::{DcOpSolution, KCL_CONSERVATION_TOL_A, PowerOverload, solve_dc_op};
pub use spice::{
    LiftReport, SkippedCard, SpiceSummary, emit_spice, lift_spice, looks_spice, write_spice,
};

pub(crate) fn escape_sexp(input: &str) -> String {
    input.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_schematic;
