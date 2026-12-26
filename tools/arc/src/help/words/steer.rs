use arc_design::Holds::{One, Plain};
use arc_design::{Word, word};

const PLACES: &[&str] = &["left", "right", "above", "below"];

pub(super) const VIEW: Word = word("view", Plain("text"), "another view than the first");
pub(super) const SIDE: Word = word("side", One(PLACES), "the side it stands on");
pub(super) const LAYER: Word = word("layer", Plain("text"), "DXF layer name");
