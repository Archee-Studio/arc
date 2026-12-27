use acadrust::entities::{LwPolyline, LwVertex, Viewport, ViewportStatusFlags};
use acadrust::objects::ObjectType;
use acadrust::tables::{BlockRecord, DimStyle, Layer, LineType, LineTypeElement, TextStyle};
use acadrust::{CadDocument, Color, DxfVersion, EntityType, Handle, LineWeight, Vector2, Vector3};

use super::Made;
use crate::flat::{Box2, Ink};
use crate::paper::{Item, ROW, Sheet};
use crate::standard::Look;

pub(super) const STYLE: &str = "ARC";
pub(super) const DOTTED: &str = "ARC_DOT";
const PLOT: &str = "monochrome.ctb";
const PATTERN: f64 = 0.25;
const WEIGHTS: [i16; 24] = [
    0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200,
    211,
];
const ALL: [Ink; 10] = [
    Ink::Outline,
    Ink::Hidden,
    Ink::Center,
    Ink::Dim,
    Ink::Hatch,
    Ink::Text,
    Ink::Frame,
    Ink::Thin,
    Ink::Cut,
    Ink::Phantom,
];

fn failed(err: &impl std::fmt::Display) -> String {
    err.to_string()
}

pub(super) fn lines(doc: &mut CadDocument, look: &Look) -> Made<()> {
    for ink in ALL {
        let pen = look.pen(ink);
        if pen.dash.is_empty() || doc.line_types.get(&pen.line).is_some() {
            continue;
        }
        let mut line = LineType::new(pen.line.as_str());
        let shape = pen.dash.iter().step_by(2).map(|part| match *part {
            long if long > 4.0 => "____",
            long if long > 2.0 => "__",
            _ => "_",
        });
        let shape = shape.collect::<Vec<_>>().join(" ");
        line.description = format!("{} {shape} {shape} {shape}", pen.line);
        for (index, part) in pen.dash.iter().enumerate() {
            let long = part / PATTERN;
            line.add_element(if index % 2 == 0 {
                LineTypeElement::dash(long)
            } else {
                LineTypeElement::space(long)
            });
        }
        line.pattern_length = pen.dash.iter().sum::<f64>() / PATTERN;
        doc.line_types.add(line).map_err(|err| failed(&err))?;
    }
    Ok(())
}

pub(super) fn weight(width: f64) -> LineWeight {
    let far = |one: i16| (f64::from(one) / 100.0 - width).abs();
    let near = WEIGHTS
        .into_iter()
        .min_by(|a, b| far(*a).total_cmp(&far(*b)));
    near.map_or(LineWeight::Default, LineWeight::Value)
}

fn ensure_layer(doc: &mut CadDocument, name: &str) -> Made<()> {
    if name.is_empty() || doc.layers.get(name).is_some() {
        return Ok(());
    }
    let mut layer = Layer::new(name);
    layer.color = Color::from_index(7);
    layer.line_weight = weight(0.25);
    "Continuous".clone_into(&mut layer.line_type);
    doc.layers.add(layer).map_err(|err| failed(&err))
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

fn uses_ink(items: &[Item], ink: Ink) -> bool {
    items.iter().any(|item| match item {
        Item::Stroke(stroke) => stroke.ink == ink,
        Item::Words(words) => words.ink == ink,
        Item::Sign(sign) => {
            uses_ink(&sign.parts, ink) || sign.tags.iter().any(|tag| tag.words.ink == ink)
        }
        Item::Angle(angle) => uses_ink(&angle.parts(), ink),
        Item::Radius(radius) => uses_ink(&radius.parts(), ink),
        _ => false,
    })
}

fn ensure_defpoints(doc: &mut CadDocument) -> Made<()> {
    if let Some(layer) = doc.layers.get_mut("Defpoints") {
        layer.is_plottable = false;
        return Ok(());
    }
    let mut layer = Layer::new("Defpoints");
    layer.color = Color::from_index(7);
    layer.line_weight = LineWeight::Default;
    "Continuous".clone_into(&mut layer.line_type);
    layer.is_plottable = false;
    doc.layers.add(layer).map_err(|err| failed(&err))
}

pub(super) fn layers(doc: &mut CadDocument, sheet: &Sheet) -> Made<()> {
    let used = |ink: Ink| {
        !Ink::RARE.contains(&ink) || uses_ink(&sheet.items, ink) || uses_ink(&sheet.frame, ink)
    };
    for ink in ALL.into_iter().filter(|ink| used(*ink)) {
        let pen = sheet.look.pen(ink);
        if doc.layers.get(&pen.name).is_some() {
            continue;
        }
        let mut layer = Layer::new(pen.name.as_str());
        layer.color = Color::from_index(pen.color);
        layer.line_weight = weight(pen.width);
        pen.line.clone_into(&mut layer.line_type);
        doc.layers.add(layer).map_err(|err| failed(&err))?;
    }
    ensure_defpoints(doc)?;
    let mut custom = Vec::new();
    for part in &sheet.parts {
        if let Some(name) = part.layer.as_deref() {
            custom.push(name);
        }
    }
    collect_item_layers(&sheet.items, &mut custom);
    collect_item_layers(&sheet.frame, &mut custom);
    for name in custom {
        ensure_layer(doc, name)?;
    }
    Ok(())
}

pub(super) fn block(doc: &mut CadDocument, name: &str) -> Made<Handle> {
    let mut record = BlockRecord::new(name);
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    record.flags.anonymous = name.starts_with('*');
    record.units = 4;
    let handle = record.handle;
    doc.block_records.add(record).map_err(|err| failed(&err))?;
    Ok(handle)
}

fn dot(doc: &mut CadDocument) -> Made<Handle> {
    let owner = block(doc, "_DotSmall")?;
    let mut ring = LwPolyline::new();
    for x in [-0.0625, 0.0625] {
        ring.vertices.push(LwVertex {
            bulge: 1.0,
            ..LwVertex::new(Vector2::new(x, 0.0))
        });
    }
    ring.is_closed = true;
    ring.constant_width = 0.125;
    ring.common.owner_handle = owner;
    doc.add_entity(EntityType::LwPolyline(ring))
        .map_err(|err| failed(&err))?;
    Ok(owner)
}

fn text_style(doc: &CadDocument) -> Handle {
    doc.text_styles
        .get(STYLE)
        .map_or(Handle::NULL, |s| s.handle)
}

fn measures(doc: &mut CadDocument, sheet: &Sheet, names: [(&str, Handle); 2]) -> Made<()> {
    let text_handle = text_style(doc);
    for (name, lead) in names {
        let mut style = DimStyle::new(name);
        style.dimtxt = sheet.text;
        style.dimasz = sheet.arrow;
        style.dimexe = 1.5;
        style.dimexo = 0.6;
        style.dimgap = 1.0;
        style.dimdli = ROW;
        style.dimtad = 1;
        style.dimtih = false;
        style.dimtoh = false;
        style.dimtfill = 1;
        style.dimscale = 1.0 / sheet.scale;
        style.dimlfac = 1.0;
        style.dimdec = 2;
        style.dimzin = 8;
        style.dimldrblk = lead;
        style.dimdsep = if sheet.look.comma { 44 } else { 46 };
        STYLE.clone_into(&mut style.dimtxsty);
        style.dimtxsty_handle = text_handle;
        doc.dim_styles.add(style).map_err(|err| failed(&err))?;
    }
    Ok(())
}

pub(super) fn measured_as(doc: &mut CadDocument, sheet: &Sheet) -> Made<(String, String)> {
    let same = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let sep = if sheet.look.comma { 44 } else { 46 };
    let mut count = 1_usize;
    loop {
        let tail = if count == 1 {
            String::new()
        } else {
            format!("_{count}")
        };
        let names = (format!("{STYLE}{tail}"), format!("{DOTTED}{tail}"));
        let Some(known) = doc.dim_styles.get(&names.0) else {
            let point = doc
                .dim_styles
                .get(DOTTED)
                .map_or(Handle::NULL, |s| s.dimldrblk);
            let made = [(names.0.as_str(), Handle::NULL), (names.1.as_str(), point)];
            measures(doc, sheet, made)?;
            return Ok(names);
        };
        if same(known.dimscale, 1.0 / sheet.scale)
            && same(known.dimtxt, sheet.text)
            && same(known.dimasz, sheet.arrow)
            && known.dimdsep == sep
        {
            return Ok(names);
        }
        count += 1;
    }
}

fn styles(doc: &mut CadDocument, sheet: &Sheet) -> Made<()> {
    let file = sheet.look.font.as_str();
    let mut font = match file.strip_suffix(".ttf") {
        Some("arial") => TextStyle::with_truetype(STYLE, "Arial"),
        Some(name) => TextStyle::with_truetype(STYLE, name),
        None => TextStyle::new(STYLE),
    };
    file.clone_into(&mut font.font_file);
    doc.text_styles.add(font).map_err(|err| failed(&err))?;
    let point = dot(doc)?;
    measures(doc, sheet, [(STYLE, Handle::NULL), (DOTTED, point)])?;
    let text_handle = text_style(doc);
    let dim_scale = 1.0 / sheet.scale;
    let dim_handle = doc.dim_styles.get(STYLE).map_or(Handle::NULL, |s| s.handle);
    let header = &mut doc.header;
    STYLE.clone_into(&mut header.current_text_style_name);
    header.current_text_style_handle = text_handle;
    STYLE.clone_into(&mut header.current_dimstyle_name);
    header.current_dimstyle_handle = dim_handle;
    header.dim_text_style_handle = text_handle;
    header.text_height = sheet.text;
    header.dim_text_height = sheet.text;
    header.dim_arrow_size = sheet.arrow;
    header.dim_ext_line_extension = 1.5;
    header.dim_ext_line_offset = 0.6;
    header.dim_line_gap = 1.0;
    header.dim_line_increment = ROW;
    header.dim_text_above = 1;
    header.dim_text_inside_horizontal = false;
    header.dim_text_outside_horizontal = false;
    header.dim_text_fill = 1;
    header.dim_scale = dim_scale;
    header.dim_linear_scale = 1.0;
    header.dim_decimal_places = 2;
    header.dim_zero_suppression = 8;
    header.dim_decimal_separator = if sheet.look.comma { ',' } else { '.' };
    Ok(())
}

pub(super) fn start(sheet: &Sheet) -> Made<CadDocument> {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    doc.header.insertion_units = 4;
    doc.header.measurement = 1;
    doc.header.linear_unit_precision = 2;
    doc.header.angular_unit_precision = 1;
    doc.header.linetype_scale = PATTERN / sheet.scale;
    doc.header.paper_space_linetype_scaling = false;
    doc.header.lineweight_display = true;
    doc.header.plotstyle_mode = true;
    doc.header.associate_dimensions = true;
    doc.header.dimension_associativity = 2;
    lines(&mut doc, &sheet.look)?;
    layers(&mut doc, sheet)?;
    styles(&mut doc, sheet)?;
    Ok(doc)
}

const fn corner(x: f64, y: f64) -> Vector3 {
    Vector3::new(x, y, 0.0)
}

pub(super) fn set_layout_props(
    layout: &mut acadrust::objects::Layout,
    (name, paper): (&str, &str),
    wide: f64,
    high: f64,
) {
    name.clone_into(&mut layout.name);
    layout.max_limits = (wide, high);
    layout.max_extents = (wide, high, 0.0);
    layout.paper_width = wide;
    layout.paper_height = high;
    if matches!(paper, "A0" | "A1" | "A2" | "A3" | "A4" | "A5") {
        layout.paper_size = format!("ISO_{paper}_({wide:.2}_x_{high:.2}_MM)");
    } else if let Some(letter) = paper.strip_prefix("ANSI ") {
        layout.paper_size = format!(
            "ANSI_{letter}_({:.2}_x_{:.2}_Inches)",
            wide / 25.4,
            high / 25.4
        );
    }
    PLOT.clone_into(&mut layout.plot_style_sheet);
    layout.plot_paper_units = 1;
    layout.plot_type = 5;
    layout.plot_rotation = 0;
    layout.plot_scale_numerator = 1.0;
    layout.plot_scale_denominator = 1.0;
    layout.plot_scale_type = 16;
    layout.plot_scale_factor = 1.0;
    layout.plot_flags.plot_centered = true;
    layout.plot_flags.use_standard_scale = true;
    layout.plot_flags.plot_plot_styles = true;
    layout.plot_flags.print_lineweights = true;
    layout.plot_flags.show_plot_styles = true;
}

pub(super) fn page(doc: &mut CadDocument, sheet: &Sheet, drawn: Option<Box2>) -> Made<Handle> {
    let (wide, high) = (sheet.width, sheet.height);
    let middle = corner(wide / 2.0, high / 2.0);
    let (look, tall) = (
        corner(middle.x / sheet.scale, middle.y / sheet.scale),
        high / sheet.scale,
    );
    if let Some(area) = drawn {
        doc.header.model_space_extents_min = corner(area.low.x, area.low.y);
        doc.header.model_space_extents_max = corner(area.high.x, area.high.y);
    }
    doc.header.model_space_limits_max = Vector2::new(wide / sheet.scale, tall);
    doc.header.paper_space_extents_min = Vector3::ZERO;
    doc.header.paper_space_extents_max = corner(wide, high);
    doc.header.paper_space_limits_max = Vector2::new(wide, high);
    if let Some(port) = doc.vports.get_mut("*Active") {
        port.view_center = Vector2::new(look.x, look.y);
        port.view_height = tall * 1.05;
        port.grid_on = false;
    }
    let name = if sheet.name.is_empty() {
        "Sheet"
    } else {
        &sheet.name
    };
    let mut owner = Handle::NULL;
    for object in doc.objects.values_mut() {
        match object {
            ObjectType::Dictionary(list) => {
                for (key, _) in &mut list.entries {
                    if key == "Layout1" {
                        name.clone_into(key);
                    }
                }
            }
            ObjectType::Layout(layout) if layout.name == "Layout1" => {
                owner = layout.block_record;
                set_layout_props(layout, (name, name), wide, high);
            }
            _ => {}
        }
    }
    let mut whole = Viewport::new();
    whole.id = 1;
    whole.status = ViewportStatusFlags::default_on();
    (whole.center, whole.view_center) = (middle, middle);
    (whole.width, whole.height) = (wide * 1.05, high * 1.05);
    whole.view_height = high * 1.05;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(whole)), name)
        .map_err(|err| failed(&err))?;
    let mut port = Viewport::new();
    port.id = 2;
    port.status = ViewportStatusFlags {
        locked: true,
        ..ViewportStatusFlags::default_on()
    };
    port.center = middle;
    (port.width, port.height) = (wide, high);
    port.view_center = look;
    port.view_height = tall;
    "Defpoints".clone_into(&mut port.common.layer);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(port)), name)
        .map_err(|err| failed(&err))?;
    Ok(owner)
}
