pub(crate) mod convert;
pub(crate) mod fit;
pub(crate) mod hints;
pub(crate) mod kind;
pub(crate) mod model;
pub(crate) mod own;
pub(crate) mod paper;
pub(crate) mod place;
pub(crate) mod text;
pub(crate) mod tooth;
pub(crate) mod unit;
pub(crate) mod value;

use arc_compiler::eval::EvaluatedPart;
use arc_kernel::solid::Body;

pub(crate) use convert::{SolvedOverlay, plain_part};
pub(crate) use fit::limits_um;
pub(crate) use hints::{CAD_HINTS, cad_hint_spec, deprecation_message};
pub(crate) use kind::{Bevel, Path, Trace, bevel, edge, face, line, spot, trace, traces};
pub(crate) use model::{Design, Even, Fact, Moved, Node, Piece, Shift};
pub(crate) use text::{intern, nearest};
pub(crate) use unit::{Dims, Unit, unit};
pub(crate) use value::{Quantity, Value};

use crate::error::PaperError;

fn held_sheet(design: &Design) -> Option<String> {
    let has_sheet = |node: &Node| node.hint("cad", "sheet").is_some();
    if has_sheet(&design.root) {
        return None;
    }
    let mut held = design
        .root
        .walk()
        .filter(|node| node.path.matches('.').count() == 1 && has_sheet(node));
    match (held.next(), held.next()) {
        (Some(only), None) => Some(only.path.clone()),
        _ => None,
    }
}

pub(crate) fn lower_evaluated(
    root: &EvaluatedPart,
    solved: Option<&SolvedOverlay>,
) -> Result<(Design, Vec<Body>), PaperError> {
    let (raw, joins) = convert::convert(root, solved)?;
    let (design, bodies) = place::run(raw.clone(), &joins, None)?;
    if let Some(held) = held_sheet(&design) {
        place::run(raw, &joins, Some(&held))
    } else {
        Ok((design, bodies))
    }
}
