use crate::help::search::{Entry, Group};
use crate::help::words::HINTS;

const SAMPLES: &[(&str, &str, &str)] = &[
    (
        "standard",
        "cad = { standard = \"TCVN\" }",
        "drawing standard of the sheet: ISO, TCVN, GOST, ANSI, or follow the settings of a reference drawing, company template",
    ),
    (
        "language",
        "cad = { language = \"vi\" }",
        "language of the whole sheet: part names, table heads, title block and headings in Vietnamese, translated",
    ),
    (
        "title",
        "cad = { title = { drawn = [\"A. Name\", \"20.12\"], checked = \"B. Name\", page = 1, pages = 2 }, standard = \"TCVN\" }",
        "fill the title block: project, name, number, drawn by, checked by, approved by, date, firm, quantity, mass, sheet number",
    ),
    (
        "layers",
        "cad = { layers = { outline = { name = \"CONTOUR\", color = 7, width = 0.5 mm } } }",
        "layer names, colours, line weights and line types of the DXF or DWG",
    ),
    (
        "font",
        "cad = { font = \"isocp.shx\" }",
        "text font of the DXF or DWG",
    ),
    (
        "views",
        "cad = { views = [\"front\", \"top\", \"left\"] }",
        "which views to draw on the sheet: front view, top view, left view, right view, bottom view, iso (3D), section view, half section",
    ),
    (
        "dims",
        "cad = { dims = [{ length = [\"rib\", \"bolts\"], side = \"left\", view = \"top\" }] }",
        "add or change one dimension (size) between two features of the part: its side, its row, its view; automatic dimensions stay",
    ),
    (
        "dims",
        "cad = { dims = [{ pitch = \"pins\" }] }",
        "dimension the pitch circle of holes on one circle; the pitch between holes in a row is automatic",
    ),
    (
        "dims",
        "cad = { dims = [{ ordinate = [\"foot\", \"pins\"] }] }",
        "ordinate dimensions: every position counted from the first feature, the datum",
    ),
    (
        "dims",
        "cad = { dims = [{ arc = \"plate.nose\" }] }",
        "the length along a round edge, with the arc sign; `nose` is the name of a round item in the outline",
    ),
    (
        "marks",
        "cad = { marks = [{ slope = true, face = \"rib.side2\" }] }",
        "slope sign on a flat face, the wedge; `taper = true` on a cone is the triangle; the ratio and the way it points come from the shape",
    ),
    (
        "marks",
        "cad = { marks = [{ edge = -0.3 mm, face = \"foot.start\", meets = \"top\" }] }",
        "limits of one edge, ISO 13715: minus is cut away, plus is left on",
    ),
    (
        "marks",
        "cad = { marks = [{ datum = \"A\", face = \"foot.start\" }, { target = \"A1\", face = \"foot.start\", size = 8 mm, at = [20 mm, 15 mm] }] }",
        "a datum target on a face",
    ),
    (
        "tables",
        "cad = { tables = [{ title = \"HOLES\", holes = \"top\" }] }",
        "a hole chart: every round hole seen in that view, named beside it and listed with X, Y and size",
    ),
    (
        "dims",
        "cad = { dims = [{ leader = \"pins\", text = \"drill with part 2\" }] }",
        "a leader with a text beside one feature",
    ),
    (
        "dims",
        "cad = { dims = [{ hide = \"pins\" }] }",
        "leave out the automatic dimension of one feature",
    ),
    (
        "dims",
        "cad = { dims = false }",
        "no automatic dimension at all; on one solid it hides only that solid",
    ),
    (
        "dims",
        "cad = { dims = [{ diameter = \"pins\", say = \"<> H7/m6\" }] }",
        "text around the value of a dimension: `say` writes a fit or a remark, `<>` stands for the value",
    ),
    (
        "dims",
        "cad = { dims = [{ length = [\"foot\", \"rib\"], side = \"below\", row = 2, shift = { along = 4 mm, away = 2 mm } }] }",
        "move or nudge one dimension on the paper: `row` counts dimension lines out from the part, `shift` nudges its line and text; the fit sizes an assembly writes by itself, such as ⌀28 k6, move with `style`",
    ),
    (
        "dims",
        "cad = { dims = [{ diameter = \"pins\", form = \"leader\", write = \"outside\" }] }",
        "the form of a radius or diameter dimension: leader, centre, across or jogged",
    ),
    (
        "centres",
        "cad = { centres = [\"bolts\", \"pins\"] }",
        "centre lines (axes) only on these features, in every view that shows them; false draws none",
    ),
    (
        "open",
        "cad = { views = [\"front\", \"left\"], open = [{ of = \"bolts\", view = \"left\", outline = [[-12 mm, -15 mm], [12 mm, -15 mm], [9 mm, 14 mm], [-11 mm, 13 mm]] }] }",
        "a local section (broken-out section, partial section) in any view, cut through the middle of one solid; `outline` is the free break line, or give `r` for a round one",
    ),
    (
        "oil",
        "cad = { oil = { of = \"base.room\", high = -150 mm, low = -180 mm, highest = \"Max\", lowest = \"Min\" } }",
        "oil level label: the two oil levels of a closed box and the words on them; short words keep clear of other lines",
    ),
    (
        "notes",
        "cad = { notes = [\"Break sharp edges\", \"Hot-dip galvanized\"] }",
        "numbered notes (text) on the sheet",
    ),
    (
        "shafts",
        "cad = { shafts = [{ speed = 1440 rpm, torque = 26 Nm }, { speed = 1440 rpm / 3, torque = 3 * 26 Nm }] }",
        "the table of power, ratio, speed and torque per turning part (technical data), values of the design",
    ),
    (
        "sheets",
        "cad = { sheets = [{ of = \"frame.post\", heat = \"241 to 286 HB\", accuracy = \"8\", title = { number = \"01\" } }] }",
        "the sheets of single parts: heat treatment, hardness, accuracy grade, written once on the assembly; `arc render FILE --part a,b -o set.dxf` puts them in one file",
    ),
    (
        "requirements",
        "cad = { requirements = { oil = \"Fill ISO VG 220 to the upper mark\", paint = false } }",
        "the usual numbered requirement notes of a drive (technical requirements), one by one",
    ),
    (
        "together",
        "cad = { together = [[\"bolts\", \"washers\", \"nuts\"]] }",
        "several part numbers (balloons) of one fastening under each other on one leader",
    ),
    (
        "title",
        "cad = { title = { widths = [70 mm, 45 mm], rows = [[{ show = \"name\", across = 2 }], [{ show = \"material\" }, { show = \"scale\" }]] } }",
        "your own title block: drawing number, revision, name, scale; `name` and `material` of the part fill the usual one",
    ),
    (
        "scale",
        "cad = { scale = 0.5, sheet = \"A3\" }",
        "fixed scale and sheet size (paper, format); left out, the sheet picks both",
    ),
    (
        "hidden",
        "cad = { hidden = false }",
        "leave out hidden (dashed) lines",
    ),
    (
        "general",
        "cad = { general = \"ISO 2768-mK\", roughness = \"Ra 3.2\" }",
        "general tolerance and general surface roughness (finish) of the sheet",
    ),
    (
        "edges",
        "cad = { edges = [-0.3 mm, 0.3 mm] }",
        "break sharp edges, deburr: the ISO 13715 state of every edge without its own size, outer then inner",
    ),
    (
        "projection",
        "cad = { projection = \"third\" }",
        "first angle or third angle projection; first is usual",
    ),
    (
        "tolerances",
        "cad = { tolerances = { length = [0.2 mm, -0.1 mm] } }",
        "a tolerance on one dimension, written on the solid that has the size",
    ),
    (
        "limits",
        "cad = { limits = true }",
        "print the ISO 286 limits beside a fit such as H7",
    ),
    (
        "turn",
        "cad = { turn = 90 deg }",
        "turn the front view on the sheet",
    ),
    (
        "style",
        "cad = { style = { gap = 14 mm, pitch = 11 mm, text = 3.5 mm } }",
        "move dimension text or a label that crosses a line: `gap` takes the first row of sizes away from the part, `pitch` spreads the rows, `text` is their height; change it in the design and render again",
    ),
];

pub(crate) const CAD: &str = "in a part";

pub(crate) fn samples(out: &mut Vec<Entry>) {
    let entry = |name: &str, form: String, note: &str| Entry {
        group: Group::Word,
        name: format!("cad.{name}"),
        form,
        note: note.to_owned(),
        place: CAD.to_owned(),
    };
    for (name, form, note) in SAMPLES {
        out.push(entry(name, (*form).to_owned(), note));
    }
    for word in HINTS.iter().filter(|hint| hint.name == "cad") {
        for word in word.words {
            if !SAMPLES.iter().any(|(name, ..)| *name == word.name) {
                let form = format!("cad = {{ {} = ... }}", word.name);
                out.push(entry(word.name, form, word.note));
            }
        }
    }
}
