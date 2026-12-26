use arc_design::Holds::{Place, Plain};
use arc_design::{Word, word};

pub(super) const FACE: &[Word] = &[
    word("of", Place, "the sloped face, such as \"ramp.side3\""),
    word("whole", Plain("flag"), "the whole part, not the face alone"),
    word(
        "moved",
        Plain("flag"),
        "turned upright, with the arc arrow and angle",
    ),
];
