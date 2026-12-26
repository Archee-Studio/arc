use arc_design::Holds::{Plain, Record};
use arc_design::{Word, word};

const LAYER: &[Word] = &[
    word("name", Plain("text"), "name in the DXF or DWG"),
    word("color", Plain("number"), "AutoCAD colour, 1 to 255"),
    word("width", Plain("length"), "line width on paper"),
    word("line", Plain("text"), "name of the line type"),
    word("dash", Plain("list"), "dash, gap, dash, gap on paper"),
];

pub(super) const LAYERS: &[Word] = &[
    word("outline", Record(LAYER), "edges seen"),
    word("hidden", Record(LAYER), "edges behind"),
    word("center", Record(LAYER), "axes"),
    word("dim", Record(LAYER), "sizes and leaders"),
    word("hatch", Record(LAYER), "cut faces"),
    word("text", Record(LAYER), "notes and tables"),
    word("frame", Record(LAYER), "border of the sheet"),
    word("thin", Record(LAYER), "threads and other thin lines"),
];
