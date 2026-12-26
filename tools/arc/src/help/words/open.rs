use arc_design::Holds::{One, Place, Plain};
use arc_design::{Word, word};

pub(super) const OPEN: &[Word] = &[
    word("of", Place, "the solid to lay open"),
    word("r", Plain("length"), "how wide to open it"),
    word("at", Plain("length"), "plane depth shift"),
    word("view", Plain("text"), "the view to open, any one drawn"),
    word(
        "margin",
        Plain("length"),
        "room beside a fastener that is laid open",
    ),
    word(
        "outline",
        Plain("list"),
        "free line [right, up] from its middle",
    ),
    word("exclude", Plain("list"), "parts left uncut"),
    word("slice", Plain("list"), "parts cut open inside it"),
    word(
        "mode",
        One(&["section", "exterior"]),
        "cut open a pocket, or show the exterior un-sectioned in a section view",
    ),
    word(
        "half",
        One(&["left", "right", "top", "bottom"]),
        "scope the opening to one half of the solid on the view centerline",
    ),
    word(
        "span",
        Plain("number"),
        "fraction of the solid kept when using half",
    ),
    word(
        "pad",
        Plain("length"),
        "outer margin around the solid when using half",
    ),
];
