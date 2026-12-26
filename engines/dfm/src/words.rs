use arc_design::Holds::{One, Plain, Record};
use arc_design::{Word, word};

pub(crate) const WORDS: &[Word] = &[
    word(
        "shop",
        Record(&[
            word("name", Plain("text"), "what the person calls it"),
            word(
                "size",
                Plain("list"),
                "the largest piece it takes: width, depth and height",
            ),
            word(
                "process",
                One(&[
                    "injection_moulding",
                    "die_casting",
                    "cnc_milling",
                    "sheet_metal",
                    "printing",
                ]),
                "how the shop makes it",
            ),
            word(
                "material",
                Plain("text"),
                "the material in the limit tables",
            ),
            word("materials", Plain("list"), "what is in stock"),
            word(
                "tool_radius",
                Plain("length"),
                "radius of the smallest cutter or nozzle",
            ),
            word(
                "depth_ratio",
                Plain("number"),
                "deepest hole, as depth over diameter",
            ),
            word(
                "tolerance",
                Plain("length"),
                "the tolerance it holds, plus or minus",
            ),
        ]),
        "the machine or shop that makes this part and all parts in it",
    ),
    word(
        "process",
        One(&["drill", "bend", "mill"]),
        "how this feature is made",
    ),
    word("diameter", Plain("length"), "drill: the diameter"),
    word("depth", Plain("length"), "drill: the depth"),
    word("radius", Plain("length"), "bend and mill: the radius"),
    word("tap", Plain("flag"), "the hole gets a thread"),
];
