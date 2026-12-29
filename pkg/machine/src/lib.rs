mod convert;
mod error;
mod fit;
mod kind;
mod model;
mod own;
mod place;
mod root;
mod text;
mod tooth;
mod unit;
mod value;

use std::collections::BTreeMap;

use arc_compiler::air::{AirPacket, SolvedPhase};
use arc_kernel::solid::Body;
use arc_kernel::units::Quantity as Solved;

pub use convert::plain_part;
pub use error::MachineError;
pub use fit::limits_um;
pub use kind::{Bevel, Path, Trace, bevel, edge, face, line, spot, trace, traces};
pub use model::{Design, Even, Fact, Fields, Moved, Node, Piece, Shift, bodies, put};
pub use text::{damerau_levenshtein, edit_dist, intern, nearest};
pub use unit::{Dims, Unit, unit};
pub use value::{Quantity, Value};

pub type Reader<'a> = &'a dyn Fn(&str) -> Option<String>;

#[derive(Clone, Debug)]
pub struct Machine {
    pub design: Design,
    pub bodies: Vec<Body>,
}

fn overlay(packet: &AirPacket<SolvedPhase>) -> Result<BTreeMap<String, Solved>, MachineError> {
    let wrong = |err: String| MachineError::Design(err);
    let decoded =
        arc_compiler::solve::decode_solved_vals(packet).map_err(|err| wrong(err.to_string()))?;
    let known = decoded.vars.into_iter().map(|var| {
        let size = Solved::new(var.value, var.dims, false).map_err(|err| wrong(err.to_string()))?;
        Ok((var.name, size))
    });
    known.collect()
}

pub fn machine(
    path: &str,
    read: Reader<'_>,
    solved: Option<&AirPacket<SolvedPhase>>,
) -> Result<Machine, MachineError> {
    let known = solved.map(overlay).transpose()?;
    let part = root::evaluate(path, read)?;
    let (raw, joins) = convert::convert(&part, known.as_ref())?;
    let design = place::run(raw, &joins)?;
    let bodies = design.bodies()?;
    if bodies.is_empty() {
        return Err(MachineError::Empty(path.to_owned()));
    }
    Ok(Machine { design, bodies })
}
