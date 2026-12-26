use arc_design::Holds::{One, Plain, Record};
use arc_design::{Word, word};

const ID: Word = word("id", Plain("text"), "its name in this record");

const SHAPE: &[Word] = &[
    word(
        "shape",
        One(&["rect", "box", "pipe"]),
        "the kind of section",
    ),
    word("height_m", Plain("length"), "rect and box: the full height"),
    word("width_m", Plain("length"), "rect and box: the full width"),
    word("t_m", Plain("length"), "box and pipe: the wall"),
    word("d_m", Plain("length"), "pipe: the outside diameter"),
];

const CASE: &[Word] = &[
    ID,
    word(
        "loads",
        Record(&[
            word("node", Plain("text"), "where it acts"),
            word("force_N", Plain("list"), "force along x, y and z"),
            word("moment_Nm", Plain("list"), "moment about x, y and z"),
        ]),
        "the forces and moments",
    ),
];

const DOFS: &[&str] = &["ux", "uy", "uz", "rx", "ry", "rz"];

const FRAME: &[Word] = &[
    word(
        "nodes",
        Record(&[
            ID,
            word("x_m", Plain("length"), "place along x"),
            word("y_m", Plain("length"), "place along y"),
            word("z_m", Plain("length"), "place along z"),
        ]),
        "the points beams run between",
    ),
    word(
        "materials",
        Record(&[
            ID,
            word("E_Pa", Plain("stress"), "Young's modulus"),
            word("nu", Plain("number"), "Poisson's ratio"),
            word("yield_Pa", Plain("stress"), "yield strength"),
            word("density_kg_m3", Plain("density"), "mass per volume"),
        ]),
        "what the beams are made of",
    ),
    word(
        "sections",
        Record(&[ID, word("profile", Record(SHAPE), "its shape and size")]),
        "the cross-sections",
    ),
    word(
        "members",
        Record(&[
            ID,
            word("n1", Plain("text"), "the node it starts at"),
            word("n2", Plain("text"), "the node it ends at"),
            word("section", Plain("text"), "the id of its section"),
            word("material", Plain("text"), "the id of its material"),
            word(
                "normal",
                Plain("list"),
                "which way the section's height points",
            ),
            word(
                "kind",
                One(&["frame", "truss"]),
                "bends, or only pulls and pushes",
            ),
            word(
                "theory",
                One(&["euler_bernoulli", "timoshenko"]),
                "the beam theory",
            ),
        ]),
        "the beams",
    ),
    word(
        "supports",
        Record(&[
            word("node", Plain("text"), "the node that is held"),
            word("dofs", One(DOFS), "the moves and turns that are stopped"),
            word(
                "prescribed",
                Record(&[
                    word("dof", One(DOFS), "which move or turn"),
                    word("value", Plain("number"), "how far"),
                ]),
                "a support that moves by a known amount",
            ),
        ]),
        "what holds the frame",
    ),
    word("load_cases", Record(CASE), "several sets of loads"),
];

pub(crate) const WORDS: &[Word] = &[
    word(
        "frame",
        Record(FRAME),
        "nodes, materials, sections, members and supports",
    ),
    word("load_case", Record(CASE), "one set of loads"),
    word(
        "safety_factor",
        Plain("number"),
        "yield over the largest stress, at least",
    ),
    word("deflection_limit", Plain("length"), "the most it may bend"),
    word("elements", Plain("number"), "pieces each beam is cut into"),
];
