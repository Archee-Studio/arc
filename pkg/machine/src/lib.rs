mod clash;
mod convert;
mod error;
mod fit;
mod gap;
mod gear;
mod kind;
mod model;
mod motion;
mod own;
mod part;
mod place;
pub mod powergraph;
mod roll;
mod root;
mod solid;
mod text;
pub mod tolerance;
mod tooth;
mod unit;
mod value;
mod wire;

use std::collections::BTreeMap;

use arc_compiler::air::{AirPacket, SectionKind, SolvedPhase, read_section};
use arc_compiler::eval::{EvaluatedPart, Program};
use arc_kernel::solid::Body;
use arc_kernel::units::Quantity as Solved;

pub use clash::{Clashes, Solids};
pub use convert::{plain_part, plain_value};
pub use error::MachineError;
pub use fit::limits_um;
pub use kind::{Bevel, Path, Trace, bevel, edge, face, faces_of, line, spot, trace, traces};
pub use model::{Design, Even, Fact, Fields, Join, Moved, Node, Piece, Shift, Step, bites, bodies, put};
pub use motion::{Motion, Pair, Roll, Spin};
pub use part::{Part, Size, density};
pub use text::{damerau_levenshtein, edit_dist, intern, nearest};
pub use unit::{Dims, Unit, unit};
pub use value::{Quantity, Value};

pub type Reader<'a> = &'a dyn Fn(&str) -> Option<String>;

#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub design: Design,
    pub bodies: Vec<Body>,
    pub motion: Motion,
}

impl Machine {
    fn new(design: Design, bodies: Vec<Body>) -> Self {
        let motion = Motion::of(&design, &bodies);
        Self {
            design,
            bodies,
            motion,
        }
    }

    #[must_use]
    pub fn pack(&self) -> Vec<u8> {
        wire::pack(&self.design)
    }

    pub fn from_air(bytes: &[u8]) -> Result<Self, MachineError> {
        let found = read_section(bytes, SectionKind::Machine)
            .map_err(|err| MachineError::Air(err.to_string()))?
            .ok_or_else(|| MachineError::Air("it was written without one".to_owned()))?;
        let design = wire::unpack(found)?;
        let bodies = design.bodies()?;
        Ok(Self::new(design, bodies))
    }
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
    made(path, &root::evaluate(path, read)?, known.as_ref())
}

#[derive(Debug)]
pub struct Draft {
    pub machine: Machine,
    pub part: EvaluatedPart,
    pub program: Program,
}

pub fn draft(path: &str, read: Reader<'_>) -> Result<Draft, MachineError> {
    let part = root::solve(path, read)?;
    Ok(Draft {
        machine: made(path, &part, None)?,
        part,
        program: root::program(path, read)?,
    })
}

fn made(
    path: &str,
    part: &EvaluatedPart,
    known: Option<&BTreeMap<String, Solved>>,
) -> Result<Machine, MachineError> {
    let (raw, joins) = convert::convert(part, known)?;
    let (design, corners) = place::run(raw, &joins)?;
    let bodies = design.bodies()?;
    if bodies.is_empty() {
        return Err(MachineError::Empty(path.to_owned()));
    }
    let made = Machine::new(design, bodies);
    corners.iter().try_for_each(|pair| made.motion.runs(pair))?;
    Ok(made)
}
