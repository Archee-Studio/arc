use acadrust::entities::{Dimension, EntityType};
use acadrust::types::{Color, LineWeight};
use acadrust::{CadDocument, Vector3};
use arc_design::{Quantity, Value};

pub(super) type Facts = Vec<(&'static str, Value)>;

pub(super) fn long(value: f64) -> Value {
    Value::Number(Quantity::length(value))
}

pub(super) fn plain(value: f64) -> Value {
    Value::Number(Quantity::plain(value))
}

pub(super) fn turn(value: f64) -> Value {
    Value::Number(Quantity::turn(value))
}

pub(super) fn point(at: Vector3) -> Value {
    Value::List(vec![long(at.x), long(at.y)])
}

pub(super) fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

pub(super) fn colour(color: Color) -> Value {
    match color {
        Color::ByLayer | Color::None => text("by layer"),
        Color::ByBlock => text("by block"),
        Color::Index(index) => plain(f64::from(index)),
        Color::Rgb { r, g, b } => text(&format!("#{r:02x}{g:02x}{b:02x}")),
    }
}

pub(super) fn weight(line: LineWeight) -> Value {
    match line.millimeters() {
        Some(width) => long(width),
        None if line.value() == -2 => text("by block"),
        None if line.value() == -3 => text("default"),
        None => text("by layer"),
    }
}

pub(super) fn bare(markup: &str) -> String {
    let mut out = String::new();
    let mut rest = markup.chars().peekable();
    while let Some(c) = rest.next() {
        match c {
            '{' | '}' => {}
            '\\' => match rest.next() {
                Some('P' | 'N' | 'n') => out.push(' '),
                Some('~') => out.push('\u{a0}'),
                Some(c @ ('\\' | '{' | '}')) => out.push(c),
                Some('S') => {
                    for c in rest.by_ref().take_while(|c| *c != ';') {
                        out.push(if matches!(c, '^' | '#') { '/' } else { c });
                    }
                }
                Some('U') => {
                    let code: String = rest.by_ref().skip(1).take(4).collect();
                    let code = u32::from_str_radix(&code, 16).ok();
                    out.extend(code.and_then(char::from_u32));
                }
                Some('L' | 'l' | 'O' | 'o' | 'K' | 'k') | None => {}
                Some(_) => {
                    rest.by_ref().find(|c| *c == ';');
                }
            },
            '%' if rest.peek() == Some(&'%') => {
                rest.next();
                match rest.next() {
                    Some('c' | 'C') => out.push('\u{2300}'),
                    Some('d' | 'D') => out.push('\u{b0}'),
                    Some('p' | 'P') => out.push('\u{b1}'),
                    Some('%') => out.push('%'),
                    _ => {}
                }
            }
            c => out.push(c),
        }
    }
    out
}

pub(super) fn kind(entity: &EntityType) -> &'static str {
    match entity {
        EntityType::Line(_) => "line",
        EntityType::Circle(_) => "circle",
        EntityType::Arc(_) => "arc",
        EntityType::Ellipse(_) => "ellipse",
        EntityType::LwPolyline(_)
        | EntityType::Polyline(_)
        | EntityType::Polyline2D(_)
        | EntityType::Polyline3D(_) => "polyline",
        EntityType::Spline(_) => "spline",
        EntityType::Text(_) | EntityType::MText(_) => "text",
        EntityType::Dimension(_) => "size",
        EntityType::Leader(_) | EntityType::MultiLeader(_) => "leader",
        EntityType::Hatch(_) => "hatch",
        EntityType::Insert(_) => "insert",
        EntityType::Table(_) => "table",
        EntityType::AttributeEntity(_) => "attribute",
        EntityType::AttributeDefinition(_) => "field",
        EntityType::Point(_) => "point",
        EntityType::Solid(_) => "solid",
        EntityType::Tolerance(_) => "tolerance",
        EntityType::Viewport(_) => "viewport",
        EntityType::XLine(_) => "xline",
        EntityType::Ray(_) => "ray",
        _ => "other",
    }
}

pub(super) const fn marker(entity: &EntityType) -> bool {
    matches!(
        entity,
        EntityType::Block(_) | EntityType::BlockEnd(_) | EntityType::Seqend(_)
    )
}

fn worded(value: &str) -> [(&'static str, Value); 2] {
    [("text", text(value)), ("shown", text(&bare(value)))]
}

pub(super) fn ends(size: &Dimension) -> Option<(Vector3, Vector3)> {
    match size {
        Dimension::Linear(own) => Some((own.first_point, own.second_point)),
        Dimension::Aligned(own) => Some((own.first_point, own.second_point)),
        Dimension::Radius(own) => Some((own.definition_point, own.angle_vertex)),
        Dimension::Diameter(own) => Some((own.definition_point, own.angle_vertex)),
        _ => None,
    }
}

pub(super) const fn angular(size: &Dimension) -> bool {
    matches!(size, Dimension::Angular2Ln(_) | Dimension::Angular3Pt(_))
}

fn form(size: &Dimension) -> &'static str {
    match size {
        Dimension::Linear(_) | Dimension::Aligned(_) => "length",
        Dimension::Radius(_) | Dimension::LargeRadial(_) => "radius",
        Dimension::Diameter(_) => "diameter",
        Dimension::Angular2Ln(_) | Dimension::Angular3Pt(_) => "angle",
        Dimension::Ordinate(_) => "ordinate",
        Dimension::Arc(_) => "arc",
    }
}

fn endless(at: Vector3, way: Vector3) -> Facts {
    vec![("at", point(at)), ("angle", turn(way.y.atan2(way.x)))]
}

fn pairs(entity: &EntityType, doc: &CadDocument) -> Facts {
    match entity {
        EntityType::Line(own) => {
            let way = own.end - own.start;
            vec![
                ("from", point(own.start)),
                ("to", point(own.end)),
                ("length", long(way.length())),
                ("angle", turn(way.y.atan2(way.x))),
            ]
        }
        EntityType::XLine(own) => endless(own.base_point, own.direction),
        EntityType::Ray(own) => endless(own.base_point, own.direction),
        EntityType::Circle(own) => vec![
            ("at", point(own.center)),
            ("d", long(2.0 * own.radius)),
            ("r", long(own.radius)),
        ],
        EntityType::Arc(own) => vec![
            ("at", point(own.center)),
            ("d", long(2.0 * own.radius)),
            ("r", long(own.radius)),
            ("start", turn(own.start_angle)),
            ("end", turn(own.end_angle)),
        ],
        EntityType::Ellipse(own) => vec![
            ("at", point(own.center)),
            ("length", long(2.0 * own.major_axis.length())),
            ("ratio", plain(own.minor_axis_ratio)),
        ],
        EntityType::LwPolyline(own) => {
            let spots = own.vertices.iter();
            let spots = spots.map(|one| point(Vector3::new(one.location.x, one.location.y, 0.0)));
            vec![
                ("points", Value::List(spots.collect())),
                ("closed", Value::Flag(own.is_closed)),
                ("width", long(own.constant_width)),
            ]
        }
        EntityType::Text(own) => {
            let mut out = vec![(
                "at",
                point(own.alignment_point.unwrap_or(own.insertion_point)),
            )];
            out.extend(worded(&own.value));
            out.extend([
                ("height", long(own.height)),
                ("angle", turn(own.rotation)),
                ("style", text(&own.style)),
            ]);
            out
        }
        EntityType::MText(own) => {
            let mut out = vec![("at", point(own.insertion_point))];
            out.extend(worded(&own.value));
            out.extend([
                ("height", long(own.height)),
                ("angle", turn(own.rotation)),
                ("style", text(&own.style)),
                ("width", long(own.rectangle_width)),
            ]);
            out
        }
        EntityType::AttributeEntity(own) => {
            let mut out = vec![("at", point(own.insertion_point)), ("tag", text(&own.tag))];
            out.extend(worded(&own.value));
            out.push(("height", long(own.height)));
            out
        }
        EntityType::AttributeDefinition(own) => {
            let mut out = vec![("at", point(own.insertion_point)), ("tag", text(&own.tag))];
            out.extend(worded(&own.default_value));
            out.push(("height", long(own.height)));
            out
        }
        EntityType::MultiLeader(own) => worded(&own.context.text_string).to_vec(),
        EntityType::Leader(own) => {
            let spots = own.vertices.iter().map(|one| point(*one)).collect();
            vec![("points", Value::List(spots))]
        }
        EntityType::Tolerance(own) => {
            let mut out = vec![("at", point(own.insertion_point))];
            out.extend(worded(&own.text));
            out
        }
        EntityType::Insert(own) => vec![
            ("at", point(own.insert_point)),
            ("block", text(&own.block_name)),
            ("angle", turn(own.rotation)),
            ("scale", plain(own.x_scale())),
        ],
        EntityType::Point(own) => vec![("at", point(own.location))],
        EntityType::Hatch(own) => vec![
            ("pattern", text(&own.pattern.name)),
            ("scale", plain(own.pattern_scale)),
            ("angle", turn(own.pattern_angle)),
        ],
        EntityType::Viewport(own) => vec![
            ("at", point(own.center)),
            ("width", long(own.width)),
            ("height", long(own.height)),
            ("scale", plain(own.height / own.view_height)),
        ],
        EntityType::Dimension(own) => {
            let measured = crate::change::sizes::size::measured(own, doc);
            let value = if angular(own) {
                turn(measured)
            } else {
                long(measured)
            };
            let base = own.base();
            let mut out = vec![
                ("form", text(form(own))),
                ("value", value),
                ("text", text(&base.text)),
                ("shown", text(&crate::change::sizes::size::shown(own, doc))),
                ("style", text(&base.style_name)),
            ];
            if matches!(**own, Dimension::Linear(_) | Dimension::Aligned(_)) {
                out.push(("line", point(own.definition_point())));
            }
            if let Some((from, to)) = ends(own) {
                out.extend([("from", point(from)), ("to", point(to))]);
            }
            out
        }
        _ => Vec::new(),
    }
}

pub(super) fn facts(entity: &EntityType, home: (&str, &str), doc: &CadDocument) -> Facts {
    let common = entity.common();
    let mut out = vec![
        ("handle", text(&format!("{:X}", common.handle.value()))),
        ("of", text(&entity.as_entity().entity_type().to_uppercase())),
        ("layer", text(&common.layer)),
        ("color", colour(common.color)),
        (
            "linetype",
            text(if common.linetype.is_empty() {
                "ByLayer"
            } else {
                &common.linetype
            }),
        ),
        ("weight", weight(common.line_weight)),
        ("space", text(home.0)),
        ("within", text(home.1)),
    ];
    let own = pairs(entity, doc);
    if let Some((_, Value::List(at))) = own.iter().find(|(name, _)| *name == "at")
        && let [x, y] = at.as_slice()
    {
        out.extend([("x", x.clone()), ("y", y.clone())]);
    }
    out.extend(own);
    let open = matches!(
        entity,
        EntityType::Unknown(_) | EntityType::XLine(_) | EntityType::Ray(_)
    );
    if !marker(entity) && !open {
        let area = entity.as_entity().bounding_box();
        if area.max.x >= area.min.x {
            out.extend([
                ("left", long(area.min.x)),
                ("right", long(area.max.x)),
                ("bottom", long(area.min.y)),
                ("top", long(area.max.y)),
            ]);
        }
    }
    out
}
