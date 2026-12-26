mod face;
mod layer;
mod medium;
mod open;
mod steer;
mod table;

use arc_design::Holds::{One, Place, Plain, Record};
use arc_design::{Hint, Word, word};

use crate::engine::ENGINES;
use face::FACE;
use layer::LAYERS;
use open::OPEN;
use table::{SIDES, TABLE, TITLE};

const MARK: &[Word] = &[
    word("face", Place, "the face it sits on, such as \"body.side\""),
    word("faces", Plain("list"), "faces a roughness mark points to"),
    word("datum", Plain("text"), "a datum letter"),
    word(
        "tolerance",
        One(&[
            "straightness",
            "flatness",
            "roundness",
            "cylindricity",
            "line profile",
            "surface profile",
            "parallelism",
            "perpendicularity",
            "angularity",
            "position",
            "concentricity",
            "symmetry",
            "run-out",
            "total run-out",
        ]),
        "a tolerance frame",
    ),
    word("value", Plain("length"), "the tolerance"),
    word("to", Plain("text"), "the datum it is measured from"),
    word("round", Plain("flag"), "the tolerance zone is round"),
    word(
        "material",
        One(&["most", "least"]),
        "most or least material",
    ),
    word("axis", Plain("flag"), "mark the axis, or the surface"),
    word("zone", Plain("text"), "zone modifier"),
    word("modifier", Plain("text"), "zone modifier"),
    word("all_around", Plain("flag"), "all around circle"),
    word("lower", Plain("record"), "composite lower tier"),
    word("second", Plain("record"), "composite lower tier"),
    word("ra", Plain("number"), "roughness Ra"),
    word("rz", Plain("number"), "roughness Rz"),
    word("machined", Plain("flag"), "must be cut, or must not be"),
    word("around", Plain("flag"), "all around"),
    word("process", Plain("text"), "how it is made"),
    word(
        "weld",
        One(&[
            "fillet", "square", "v", "bevel", "y", "u", "j", "plug", "spot",
        ]),
        "a weld",
    ),
    word("size", Plain("text"), "weld size, such as \"a5\""),
    word("length", Plain("text"), "length of the weld"),
    word("both", Plain("flag"), "weld on both sides"),
    word("other", Plain("flag"), "weld on the other side"),
    word("site", Plain("flag"), "welded on site"),
    word(
        "centre",
        Plain("text"),
        "a centre hole, such as \"A 4/8.5\"",
    ),
    word("keep", Plain("flag"), "whether the centre hole stays"),
    word(
        "taper",
        Plain("flag"),
        "taper sign on a round face; the ratio and the way it falls come from the shape",
    ),
    word(
        "edge",
        Plain("length"),
        "limits of one edge, ISO 13715: minus is cut away, plus is left on; two lengths give both",
    ),
    word("meets", Plain("text"), "the second face of the marked edge"),
    word("target", Plain("text"), "datum target, such as \"A1\""),
    word(
        "at",
        Plain("list"),
        "target place from the left or front, then up",
    ),
    word(
        "slope",
        Plain("flag"),
        "slope sign on a flat face at an angle; the ratio and the way it falls come from the shape",
    ),
    word("text", Plain("text"), "a note"),
    steer::VIEW,
    steer::SIDE,
    steer::LAYER,
];

const SIZE: &[Word] = &[
    word(
        "length",
        Plain("list"),
        "features a length runs between, or one edge",
    ),
    word(
        "ordinate",
        Plain("list"),
        "features measured from the first",
    ),
    word("radius", Place, "a round feature sized by its radius"),
    word("diameter", Place, "a round feature sized by its diameter"),
    word("pitch", Place, "holes on one circle"),
    word(
        "angle",
        Plain("list"),
        "two edges, or a hub and two features",
    ),
    word(
        "arc",
        Place,
        "a round edge sized by its length along the curve",
    ),
    word("leader", Place, "a feature with a `text` beside it"),
    word("hide", Place, "an automatic size to leave out"),
    steer::SIDE,
    word("row", Plain("number"), "1 is nearest the part"),
    word("base", Plain("flag"), "every length from the first feature"),
    word("along", Place, "the edge a length runs along"),
    word("aligned", Plain("flag"), "aligned linear size"),
    word("through", Place, "a feature the dimension line passes"),
    word("toward", Plain("angle"), "direction from the centre"),
    word(
        "form",
        One(&["leader", "centre", "across", "jogged"]),
        "the line of a radius or diameter",
    ),
    word(
        "write",
        One(&["inside", "outside"]),
        "where its text stands",
    ),
    word(
        "shift",
        Record(&[
            word("along", Plain("length"), "along the line"),
            word("away", Plain("length"), "away from the part"),
        ]),
        "a nudge on paper",
    ),
    word(
        "say",
        Plain("text"),
        "text around the value, such as \"(<>)\"",
    ),
    word("text", Plain("text"), "what a leader says"),
    word("label", Plain("text"), "match a dimension label to steer"),
    word("kind", Plain("text"), "match a dimension kind to steer"),
    steer::VIEW,
    steer::LAYER,
];

const NUMBER: &[Word] = &[
    word("size", Plain("length"), "height, or times the text"),
    word("small", Plain("length"), "height on a small sheet"),
    word("under", Plain("length"), "widest sheet that is small"),
    word(
        "step",
        Plain("length"),
        "usual spacing, or times the height",
    ),
    word("widest", Plain("length"), "widest spacing"),
    word("least", Plain("length"), "smallest spacing"),
    word("shelf", Plain("length"), "length of the shelf"),
    word("gap", Plain("length"), "from the shelf to the number"),
    word("circle", Plain("length"), "across the circle"),
];

const STYLE: &[Word] = &[
    word("text", Plain("length"), "height of the figures"),
    word("arrow", Plain("length"), "length of an arrow"),
    word("gap", Plain("length"), "from the part to the first row"),
    word("pitch", Plain("length"), "from row to row"),
    word("digits", Plain("number"), "decimals of every size"),
    word("upright", Plain("flag"), "keep every figure level"),
    word("comma", Plain("flag"), "write 12,5 for 12.5"),
    word(
        "hatch",
        Plain("list"),
        "two spacings of hatch lines for neighbours",
    ),
    word("number", Record(NUMBER), "size and spacing of part numbers"),
    word(
        "chamfer",
        One(&["C", "x"]),
        "how a 45 degree chamfer is written: C writes C2, x writes 2 x 45°",
    ),
];

const NUMBERS: &[Word] = &[
    word("form", One(&["shelf", "circle"]), "what a number stands in"),
    word(
        "order",
        One(&["around", "list"]),
        "count round each view, or as the model lists the parts",
    ),
    word("from", Plain("number"), "the first number"),
    word(
        "last",
        Plain("list"),
        "parts that take the last numbers, so the others keep theirs",
    ),
];

const DRAWING: &[Word] = &[
    word(
        "views",
        One(&[
            "front",
            "top",
            "left",
            "right",
            "bottom",
            "iso",
            "section",
            "section_top",
            "section_front",
            "half",
        ]),
        "the views to draw",
    ),
    word(
        "sections",
        Plain("list"),
        "places along the axis to cut across",
    ),
    word(
        "section_path",
        Plain("list"),
        "corners of a stepped cut, seen from above",
    ),
    word(
        "open",
        Record(OPEN),
        "local sections: names of fasteners or solids to lay open; false opens none",
    ),
    word(
        "medium",
        Record(medium::MEDIUM),
        "liquid, gas, or bulk medium chambers: record, list, or false",
    ),
    word(
        "oil",
        Record(medium::OIL),
        "deprecated alias for cad.medium (use cad.medium with kind = \"oil\")",
    ),
    word(
        "short",
        Plain("list"),
        "a plain stretch to leave out, from and to",
    ),
    word(
        "roughness",
        Plain("text"),
        "general roughness, such as \"Ra 3.2\"",
    ),
    word(
        "edges",
        Plain("list"),
        "ISO 13715 edge state: [outer, inner]",
    ),
    word(
        "general",
        Plain("text"),
        "general tolerances, such as \"ISO 2768-mK\"",
    ),
    word("scale", Plain("number"), "scale of the sheet"),
    word(
        "shaded",
        Plain("flag"),
        "draw flat shading on isometric views",
    ),
    word("sheet", Plain("text"), "sheet size, such as \"A3\""),
    word(
        "thru",
        Plain("flag"),
        "append THRU on full-depth hole callouts",
    ),
    word("turn", Plain("angle"), "turn of the front view"),
    word(
        "aux",
        Record(FACE),
        "a true size view square to a sloped face",
    ),
    word(
        "details",
        Record(&[
            word("of", Place, "the solid to enlarge"),
            word("scale", Plain("number"), "how much larger"),
            word("r", Plain("length"), "radius of the circle around it"),
            word("view", Plain("text"), "partial view camera"),
            word("boundary", One(&["wave", "circle", "none"]), "partial edge"),
        ]),
        "a spot enlarged",
    ),
    word(
        "projection",
        One(&["first", "third"]),
        "symbol and order of the views",
    ),
    word(
        "limits",
        Plain("flag"),
        "print ISO 286 limits beside each fit",
    ),
    word(
        "tolerances",
        Plain("record"),
        "a tolerance on one size of a solid",
    ),
    word("thread", Plain("text"), "a thread, such as \"M10\""),
    word("lines", Plain("list"), "lines on a face that cut nothing"),
    word("marks", Record(MARK), "marks on faces"),
    word(
        "half",
        One(&["upper", "lower"]),
        "cut one half of a round part",
    ),
    word(
        "slant",
        Plain("angle"),
        "slanted tooth lines on a round solid",
    ),
    word("hidden", Plain("flag"), "draw hidden lines"),
    word("phantom", Plain("flag"), "draw phantom circles"),
    word("margins", Plain("record"), "sheet border margins"),
    word(
        "dims",
        Record(SIZE),
        "only these sizes, false for none, or records that change one",
    ),
    word("auto", Plain("flag"), "false draws only the `dims` records"),
    word(
        "centres",
        Plain("list"),
        "features with centre lines, or false",
    ),
    word("style", Record(STYLE), "one look for every size"),
    word(
        "standard",
        Plain("text"),
        "every setting at once: \"ISO\", \"DIN\", \"TCVN\", \"GOST\", \"ASME\", \"JIS\", \"GB\", \"BS\", \"KS\", \"IS\", \"NF\", \"ANSI\", a drawing to follow, or a record",
    ),
    word("defaults", Plain("record"), "standard defaults"),
    steer::LAYER,
    word(
        "layers",
        Record(LAYERS),
        "name, colour and width of each kind of line",
    ),
    word(
        "font",
        Plain("text"),
        "font file of the DXF or DWG, such as \"arial.ttf\"",
    ),
    word(
        "hatch",
        Plain("flag"),
        "false leaves out the hatch when cut",
    ),
    word("at", Plain("length"), "where to place the diameter"),
    word("whole", Plain("flag"), "keep whole in a section"),
    word(
        "ring",
        One(&["inner", "outer"]),
        "which ring of a rolling support this is, so verify checks how its axle is held",
    ),
    word(
        "carries",
        One(&["both", "start", "end", "none"]),
        "which way a support passes a push from inner to outer ring: end is toward its end face",
    ),
    word("circles", Plain("list"), "circles to draw"),
    word("throat", Plain("length"), "concave pitch throat radius"),
    word("frame", Plain("flag"), "draw the sheet frame"),
    word("notes", Plain("list"), "notes on the sheet"),
    word(
        "numbers",
        Record(NUMBERS),
        "part numbers: \"shelf\" or \"circle\", or how they count",
    ),
    word(
        "together",
        Plain("list"),
        "groups of parts whose numbers share one leader",
    ),
    word("tables", Record(TABLE), "tables on the sheet"),
    word(
        "shafts",
        Plain("list"),
        "the table of power, speed and torque: rows { speed, torque }, a record, or false",
    ),
    word(
        "kind",
        One(&[
            "part",
            "cast",
            "turned",
            "toothed",
            "bevel",
            "worm",
            "worm wheel",
        ]),
        "what a made part is, so its sheet gets what that kind owes; std parts state it",
    ),
    word(
        "heat",
        Plain("text"),
        "heat treatment or hardness; false for none",
    ),
    word("accuracy", Plain("text"), "accuracy grade of the teeth"),
    word(
        "cast",
        Plain("text"),
        "radius and draft of unmarked cast corners",
    ),
    word(
        "teeth",
        Record(TABLE),
        "the tooth data table: title, place, or false",
    ),
    word(
        "sheets",
        Plain("list"),
        "hints for part sheets: rows { of = \"frame.post\", heat = ... }",
    ),
    word(
        "requirements",
        Plain("record"),
        "the usual notes for oil, run, play, seal, paint: change one, false for one or all",
    ),
    word(
        "title",
        Record(TITLE),
        "the title block: what to write in it, or rows of your own; what you leave out stays empty",
    ),
    word(
        "language",
        One(&["en", "vi"]),
        "the language of every word Arc writes on the sheet, parts list and title block included",
    ),
    word(
        "corner",
        Record(TABLE),
        "the rows of the title block a standard sets",
    ),
    word("heading", Plain("text"), "the line above the notes"),
    word("zones", Plain("flag"), "ISO 5457 zone grid"),
    word("tolerance_table", Plain("text"), "ISO 2768-1 table"),
    word("iso2768", Plain("text"), "ISO 2768-1 class"),
    word("finish", Plain("text"), "general roughness"),
    word("hex", Plain("length"), "hex across-flats width"),
    word("hex_both", Plain("flag"), "both hex faces chamfered"),
    word("split", Plain("flag"), "diagonal split ring elevation mark"),
    word(
        "knurl",
        Record(&[
            word("kind", One(&["diamond", "straight"]), "the pattern"),
            word("pitch", Plain("length"), "between two ridges"),
        ]),
        "a knurled round face: true, a kind, or a kind with its pitch",
    ),
    word(
        "rolling",
        One(&["ball", "taper", "cylinder", "seal"]),
        "rolling element type",
    ),
    word("slope", Plain("angle"), "tapered roller angle"),
    word(
        "opens",
        Plain("length"),
        "how far round an assembly lays this part open",
    ),
    word(
        "parts",
        Record(&[
            word(
                "columns",
                Record(&[
                    word("head", Plain("text"), "the heading"),
                    word(
                        "show",
                        Plain("text"),
                        "number, count, or a value of each part",
                    ),
                    word("width", Plain("length"), "width of the column"),
                    word("align", One(SIDES), "where its text sits"),
                ]),
                "the columns, left to right",
            ),
            word("row", Plain("length"), "height of a row"),
            word("text", Plain("length"), "height of its text"),
            word(
                "continue",
                Plain("flag"),
                "goes on beside the title block when the sheet is full",
            ),
        ]),
        "the parts list, or false for none",
    ),
    word(
        "symbol",
        Plain("record"),
        "declarative 2D symbol layers replacing raw section or end lines",
    ),
    word(
        "overlay",
        Plain("record"),
        "declarative 2D post-projection overlay items per view",
    ),
    word(
        "diagram",
        Plain("record"),
        "declarative 2D view items for a bodyless schematic",
    ),
];

const SOLID: &[Word] = &[
    word(
        "section",
        Plain("list"),
        "corners of the true section, seen along the axis",
    ),
    word("count", Plain("number"), "how often it repeats in one turn"),
    word("twist", Plain("angle"), "turn from one end to the other"),
    word("at", Plain("length"), "where along the axis it is drawn"),
    word("apex", Plain("length"), "where it shrinks to a point"),
];

pub(crate) const HINTS: &[Hint] = &{
    let [cae, cfd, dfm, cam, mbd, eda, dfa, bom, eco, aec, bim] = ENGINES;
    [
        Hint {
            name: "cad",
            note: "how to draw it",
            words: DRAWING,
        },
        Hint {
            name: cae.hint,
            note: "strength: bending and stress in a frame of beams",
            words: cae.words,
        },
        Hint {
            name: cfd.hint,
            note: "flow: pressure and heat in pipes",
            words: cfd.words,
        },
        Hint {
            name: dfm.hint,
            note: "making: walls, holes, bends and draft for one shop",
            words: dfm.words,
        },
        Hint {
            name: cam.hint,
            note: "toolpaths: drill, chamfer and tap inside the stock",
            words: cam.words,
        },
        Hint {
            name: mbd.hint,
            note: "dynamics: mobility, inertia, actuators and joint limits",
            words: mbd.words,
        },
        Hint {
            name: eda.hint,
            note: "electronics: traces, isolation, thermal and enclosure clearance",
            words: eda.words,
        },
        Hint {
            name: dfa.hint,
            note: "assembly: operations, efficiency, tool access and poka-yoke checks",
            words: dfa.words,
        },
        Hint {
            name: bom.hint,
            note: "bill of materials: rollup, mass, cost, lead time and sourcing",
            words: bom.words,
        },
        Hint {
            name: eco.hint,
            note: "engineering change: classification, deltas, blockers and signoffs",
            words: eco.words,
        },
        Hint {
            name: aec.hint,
            note: "structural and building: loads, deflection, drift, egress and datums",
            words: aec.words,
        },
        Hint {
            name: bim.hint,
            note: "building model: hierarchy, clashes, quantities and LOD audit",
            words: bim.words,
        },
        Hint {
            name: arc_dossier::HINT,
            note: "the dossier: its look, revision and date",
            words: &arc_dossier::WORDS,
        },
        Hint {
            name: "mesh",
            note: "the true shape in STEP, STL and GLB files",
            words: SOLID,
        },
    ]
};
