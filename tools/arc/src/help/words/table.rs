use arc_design::Holds::{One, Place, Plain, Record};
use arc_design::{Word, word};

pub(super) const SIDES: &[&str] = &["left", "middle", "right"];
const SPOTS: &[&str] = &[
    "top right",
    "top left",
    "bottom left",
    "above title",
    "beside title",
];

const CELL: &[Word] = &[
    word("text", Plain("text"), "what it says"),
    word("show", Place, "scale, sheet, or a value of the part"),
    word("head", Plain("text"), "a word before what it shows"),
    word("wrap", Plain("flag"), "breaks a long text into lines"),
    word("across", Plain("number"), "columns it spans"),
    word("down", Plain("number"), "rows it spans"),
    word("height", Plain("length"), "height of its text"),
    word("align", One(SIDES), "where its text sits"),
    word(
        "split",
        Plain("list"),
        "two texts in a corner cut by a diagonal",
    ),
];

pub(super) const TABLE: &[Word] = &[
    word("title", Plain("text"), "the line above it"),
    word("place", One(SPOTS), "where it sits on the sheet"),
    word("widths", Plain("list"), "width of each column"),
    word("rows", Record(CELL), "rows of cells"),
    word(
        "holes",
        Plain("text"),
        "hole chart: every round hole seen in this view, with its name, X, Y and size",
    ),
    word("row", Plain("length"), "height of a row"),
    word("text", Plain("length"), "height of its text"),
];

pub(super) const TITLE: &[Word] = &[
    word("name", Plain("text"), "name of the drawing"),
    word("note", Plain("text"), "the line under it"),
    word("project", Plain("text"), "the project it belongs to"),
    word("number", Plain("text"), "number of the drawing"),
    word("drawn", Plain("text"), "who drew it, or [name, date]"),
    word("guided", Plain("text"), "who guided it, or [name, date]"),
    word("checked", Plain("text"), "who checked it, or [name, date]"),
    word(
        "approved",
        Plain("text"),
        "who approved it, or [name, date]",
    ),
    word("organisation", Plain("text"), "the firm or the school"),
    word("quantity", Plain("text"), "how many to make"),
    word("mass", Plain("text"), "mass in kg"),
    word("page", Plain("text"), "number of this sheet"),
    word("pages", Plain("text"), "how many sheets there are"),
    word("widths", Plain("list"), "width of each column"),
    word(
        "rows",
        Record(CELL),
        "rows of cells, for a block of your own",
    ),
    word("row", Plain("length"), "height of a row"),
    word("text", Plain("length"), "height of its text"),
];
