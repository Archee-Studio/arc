use crate::codec::dxf::Made;
use crate::codec::dxf::doc::{
    BlockRecord, Common, DimStyle, Doc, EntityKind, Handle, Layer, LineType, LwVertex, TextStyle,
    Vec2, Vec3, ViewportEntity,
};
pub(crate) use crate::ink::flat::{Box2, Ink};
pub(crate) use crate::ink::paper::{Item, Look, ROW, Sheet};

pub(crate) const STYLE: &str = "ARC";
pub(crate) const DOTTED: &str = "ARC_DOT";
const PLOT: &str = "monochrome.ctb";
const PATTERN: f64 = 0.25;
const WEIGHTS: [i16; 24] = [
    0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200,
    211,
];
const ALL: [Ink; 8] = [
    Ink::Outline,
    Ink::Hidden,
    Ink::Center,
    Ink::Dim,
    Ink::Hatch,
    Ink::Text,
    Ink::Frame,
    Ink::Thin,
];

fn lines(doc: &mut Doc, look: &Look) {
    for ink in ALL {
        let pen = look.pen(ink);
        if pen.dash.is_empty() || doc.has_line_type(&pen.line) {
            continue;
        }
        let shape = pen.dash.iter().step_by(2).map(|part| match *part {
            long if long > 4.0 => "____",
            long if long > 2.0 => "__",
            _ => "_",
        });
        let shape = shape.collect::<Vec<_>>().join(" ");
        let elements: Vec<f64> = pen
            .dash
            .iter()
            .enumerate()
            .map(|(index, part)| {
                let long = part / PATTERN;
                if index % 2 == 0 { long } else { -long }
            })
            .collect();
        let pattern_length = pen.dash.iter().sum::<f64>() / PATTERN;
        let handle = doc.allocate_handle();
        doc.line_types.push(LineType {
            handle,
            name: pen.line.clone(),
            description: format!("{} {shape} {shape} {shape}", pen.line),
            elements,
            pattern_length,
        });
    }
}

pub(crate) fn weight(width: f64) -> i16 {
    let far = |one: i16| (f64::from(one) / 100.0 - width).abs();
    WEIGHTS
        .into_iter()
        .min_by(|a, b| far(*a).total_cmp(&far(*b)))
        .unwrap_or(-3)
}

fn ensure_layer(doc: &mut Doc, name: &str) {
    if name.is_empty() || doc.has_layer(name) {
        return;
    }
    let handle = doc.allocate_handle();
    doc.layers.push(Layer {
        handle,
        name: name.to_owned(),
        color: 7,
        line_weight: weight(0.25),
        linetype: "Continuous".to_owned(),
    });
}

fn collect_item_layers<'a>(items: &'a [Item], out: &mut Vec<&'a str>) {
    for item in items {
        match item {
            Item::Sign(sign) => {
                if let Some(name) = sign.layer.as_deref() {
                    out.push(name);
                }
                collect_item_layers(&sign.parts, out);
            }
            Item::Dim(dim) => {
                if let Some(name) = dim.layer.as_deref() {
                    out.push(name);
                }
            }
            Item::Angle(angle) => {
                if let Some(name) = angle.layer.as_deref() {
                    out.push(name);
                }
            }
            Item::Radius(radius) => {
                if let Some(name) = radius.layer.as_deref() {
                    out.push(name);
                }
            }
            _ => {}
        }
    }
}

fn layers(doc: &mut Doc, sheet: &Sheet) {
    let thin = |item: &Item| matches!(item, Item::Stroke(stroke) if stroke.ink == Ink::Thin);
    let more = sheet.items.iter().any(thin);
    for ink in ALL.into_iter().filter(|ink| *ink != Ink::Thin || more) {
        let pen = sheet.look.pen(ink);
        if doc.has_layer(&pen.name) {
            continue;
        }
        let handle = doc.allocate_handle();
        doc.layers.push(Layer {
            handle,
            name: pen.name.clone(),
            color: pen.color,
            line_weight: weight(pen.width),
            linetype: pen.line.clone(),
        });
    }
    let mut custom = Vec::new();
    for part in &sheet.parts {
        if let Some(name) = part.layer.as_deref() {
            custom.push(name);
        }
    }
    collect_item_layers(&sheet.items, &mut custom);
    collect_item_layers(&sheet.frame, &mut custom);
    for name in custom {
        ensure_layer(doc, name);
    }
}

pub(crate) fn block(doc: &mut Doc, name: &str) -> Handle {
    let handle = doc.allocate_handle();
    let begin_handle = doc.allocate_handle();
    let end_handle = doc.allocate_handle();
    doc.blocks.push(BlockRecord {
        handle,
        begin_handle,
        end_handle,
        name: name.to_owned(),
        layout_handle: Handle::NULL,
        units: 4,
        paper_space: false,
    });
    handle
}

fn dot(doc: &mut Doc) -> Handle {
    let owner = block(doc, "_DotSmall");
    let common = Common {
        owner,
        ..Common::default()
    };
    let kind = EntityKind::LwPolyline {
        vertices: vec![
            LwVertex {
                p: Vec2::new(-0.0625, 0.0),
                bulge: 1.0,
            },
            LwVertex {
                p: Vec2::new(0.0625, 0.0),
                bulge: 1.0,
            },
        ],
        closed: true,
        constant_width: 0.125,
    };
    let _h = doc.add_entity(common, kind);
    owner
}

fn styles(doc: &mut Doc, sheet: &Sheet) {
    let file = sheet.look.font.as_str();
    let style_handle = doc.allocate_handle();
    doc.text_styles.push(TextStyle {
        handle: style_handle,
        name: STYLE.to_owned(),
        font_file: file.to_owned(),
        truetype: file.strip_suffix(".ttf").map(str::to_uppercase),
        oblique_rad: sheet.look.lean,
    });
    let point = dot(doc);
    for (name, lead) in [(STYLE, Handle::NULL), (DOTTED, point)] {
        let handle = doc.allocate_handle();
        doc.dim_styles.push(DimStyle {
            handle,
            name: name.to_owned(),
            dimtxt: sheet.text,
            dimasz: sheet.arrow,
            dimexe: 1.5,
            dimexo: 0.6,
            dimgap: 1.0,
            dimdli: ROW,
            dimtad: 1,
            dimtih: false,
            dimtoh: false,
            dimtfill: 1,
            dimscale: 1.0 / sheet.scale,
            dimlfac: 1.0,
            dimdec: 2,
            dimzin: 8,
            dimldrblk: lead,
            dimdsep: if sheet.look.comma { 44 } else { 46 },
            dimtxsty: style_handle,
        });
    }
}

pub(crate) fn start(sheet: &Sheet) -> Made<Doc> {
    let mut doc = Doc::new();
    doc.header.insunits = 4;
    doc.header.measurement = 1;
    doc.header.ltscale = PATTERN / sheet.scale;
    doc.header.psltscale = false;
    doc.header.dimassoc = 2;
    lines(&mut doc, &sheet.look);
    layers(&mut doc, sheet);
    styles(&mut doc, sheet);
    Ok(doc)
}

const fn corner(x: f64, y: f64) -> Vec3 {
    Vec3::new(x, y, 0.0)
}

pub(crate) fn page(doc: &mut Doc, sheet: &Sheet, drawn: Option<Box2>) -> Handle {
    let (wide, high) = (sheet.width, sheet.height);
    let middle = corner(wide / 2.0, high / 2.0);
    let (look, tall) = (
        corner(middle.x / sheet.scale, middle.y / sheet.scale),
        high / sheet.scale,
    );
    if let Some(area) = drawn {
        doc.header.model_ext_min = corner(area.low.x, area.low.y);
        doc.header.model_ext_max = corner(area.high.x, area.high.y);
    }
    doc.header.model_lim_max = Vec2::new(wide / sheet.scale, tall);
    doc.header.paper_ext_min = Vec3::ZERO;
    doc.header.paper_ext_max = corner(wide, high);
    doc.header.paper_lim_max = Vec2::new(wide, high);
    doc.vport_center = Vec2::new(look.x, look.y);
    doc.vport_height = tall * 1.05;
    let name = if sheet.name.is_empty() {
        "Sheet"
    } else {
        &sheet.name
    };
    let owner = doc.handles.paper_block;
    let vp1_common = Common {
        owner,
        ..Common::default()
    };
    let vp1 = doc.add_entity(
        vp1_common,
        EntityKind::Viewport(Box::new(ViewportEntity {
            id: 1,
            center: middle,
            width: wide * 1.05,
            height: high * 1.05,
            view_center: middle,
            view_height: high * 1.05,
            status_flags: 32768,
        })),
    );
    let vp2_common = Common {
        owner,
        layer: "Defpoints".to_owned(),
        ..Common::default()
    };
    let _vp2 = doc.add_entity(
        vp2_common,
        EntityKind::Viewport(Box::new(ViewportEntity {
            id: 2,
            center: middle,
            width: wide,
            height: high,
            view_center: look,
            view_height: tall,
            status_flags: 49152,
        })),
    );
    if let Some(dict) = doc.dicts.get_mut(&doc.handles.layout_dict) {
        for (key, _) in &mut dict.entries {
            if key == "Layout1" {
                name.clone_into(key);
            }
        }
    }
    for layout in &mut doc.layouts {
        if !layout.is_model {
            name.clone_into(&mut layout.name);
            layout.paper_width = wide;
            layout.paper_height = high;
            if sheet.name.starts_with('A') {
                layout.paper_size = format!("ISO_{name}_({wide:.2}_x_{high:.2}_MM)");
            }
            PLOT.clone_into(&mut layout.plot_style_sheet);
            layout.last_viewport = vp1;
        }
    }
    owner
}
