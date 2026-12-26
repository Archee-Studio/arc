use arc_design::Holds::{One, Place, Plain};
use arc_design::{Word, word};

pub(super) const MEDIUM: &[Word] = &[
    word("of", Place, "the hollow that holds it"),
    word(
        "kind",
        One(&[
            "oil",
            "water",
            "coolant",
            "fuel",
            "liquid",
            "gas",
            "granular",
            "soil",
            "concrete",
            "solid_fill",
        ]),
        "the medium inside the chamber",
    ),
    word(
        "mode",
        One(&["bath", "surface", "fill"]),
        "how the medium is drawn",
    ),
    word("high", Plain("length"), "upper surface level along `up`"),
    word("low", Plain("length"), "optional lower level along `up`"),
    word("label", Plain("text"), "label for a single level"),
    word("highest", Plain("text"), "words at the highest level"),
    word("lowest", Plain("text"), "words at the lowest level"),
    word(
        "up",
        Plain("list"),
        "unit vector pointing up, default [0, 0, 1]",
    ),
    word(
        "vented",
        Plain("flag"),
        "true requires drain and vent plugs; false skips sealed chambers",
    ),
    word("views", Plain("list"), "views to mark"),
];

pub(super) const OIL: &[Word] = &[
    word("of", Place, "the hollow that holds it"),
    word("high", Plain("length"), "highest level, up from the origin"),
    word("low", Plain("length"), "lowest level, up from the origin"),
    word("highest", Plain("text"), "the words at the highest level"),
    word("lowest", Plain("text"), "the words at the lowest level"),
    word("views", Plain("list"), "views to mark"),
];
