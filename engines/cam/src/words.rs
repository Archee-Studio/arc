use arc_design::Holds::{One, Plain, Record};
use arc_design::{Word, word};

pub(crate) const WORDS: &[Word] = &[
    word(
        "stock",
        Record(&[
            word("x_min", Plain("length"), "left end of the stock"),
            word("x_max", Plain("length"), "right end of the stock"),
            word("y_min", Plain("length"), "front of the stock"),
            word("y_max", Plain("length"), "back of the stock"),
            word("top", Plain("length"), "height of its top face"),
            word("thickness", Plain("length"), "from top to bottom"),
            word(
                "exit_clearance",
                Plain("length"),
                "free space under a through hole",
            ),
        ]),
        "the block it is cut from",
    ),
    word(
        "form",
        One(&["through", "blind"]),
        "whether the hole goes right through",
    ),
    word(
        "operations",
        Record(&[
            word(
                "kind",
                One(&["drill", "chamfer", "tap", "assemble", "pocket"]),
                "the step",
            ),
            word("diameter", Plain("length"), "drill and tap: the diameter"),
            word("depth", Plain("length"), "drill: the depth"),
            word(
                "depth_ref",
                One(&["cylinder", "tip"]),
                "drill: what the depth is measured to",
            ),
            word("point_angle", Plain("angle"), "drill: angle of the tip"),
            word("wall_taper", Plain("angle"), "drill: taper of the wall"),
            word("size", Plain("length"), "chamfer: its size"),
            word("angle", Plain("angle"), "chamfer: its angle"),
            word("pitch", Plain("length"), "tap: the pitch"),
            word("full_depth", Plain("length"), "tap: depth of full thread"),
            word("lead", One(&["A", "B", "C"]), "tap: the form of its lead"),
            word(
                "method",
                One(&["cut", "form"]),
                "tap: how the thread is made",
            ),
            word("step", Plain("text"), "assemble: what to do"),
            word("width", Plain("length"), "pocket: width"),
            word("length", Plain("length"), "pocket: length"),
            word("tool_radius", Plain("length"), "pocket: cutter radius"),
            word(
                "corner_radius",
                Plain("length"),
                "pocket: minimum inside corner radius",
            ),
            word("stepover", Plain("length"), "pocket: radial stepover"),
            word("stepdown", Plain("length"), "pocket: axial stepdown"),
            word(
                "max_depth_ratio",
                Plain("number"),
                "pocket: maximum depth over width",
            ),
            word(
                "source",
                Plain("text"),
                "where the numbers come from, as table#row",
            ),
        ]),
        "the steps, in order",
    ),
];
