use std::f64::consts::TAU;

use acadrust::entities::{AttachmentPoint, TextHorizontalAlignment};
use acadrust::{CadDocument, EntityType};

use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::ink::paper::{Anchor, Item, Sheet, Words};

fn ink_from_layer(layer: &str) -> Ink {
    match layer.to_ascii_uppercase().as_str() {
        "HIDDEN" => Ink::Hidden,
        "CENTER" | "CENTRE" | "AXIS" => Ink::Center,
        "DIM" | "DIMENSION" | "DIMENSIONS" => Ink::Dim,
        "HATCH" => Ink::Hatch,
        "TEXT" => Ink::Text,
        "FRAME" | "BORDER" => Ink::Frame,
        "THIN" => Ink::Thin,
        _ => Ink::Outline,
    }
}

fn anchor_from_text(align: TextHorizontalAlignment) -> Anchor {
    match align {
        TextHorizontalAlignment::Center | TextHorizontalAlignment::Middle => Anchor::Middle,
        TextHorizontalAlignment::Right => Anchor::Right,
        TextHorizontalAlignment::Left
        | TextHorizontalAlignment::Aligned
        | TextHorizontalAlignment::Fit => Anchor::Left,
    }
}

fn anchor_from_mtext(attachment: AttachmentPoint) -> Anchor {
    match attachment {
        AttachmentPoint::TopCenter
        | AttachmentPoint::MiddleCenter
        | AttachmentPoint::BottomCenter => Anchor::Middle,
        AttachmentPoint::TopRight
        | AttachmentPoint::MiddleRight
        | AttachmentPoint::BottomRight => Anchor::Right,
        AttachmentPoint::TopLeft | AttachmentPoint::MiddleLeft | AttachmentPoint::BottomLeft => {
            Anchor::Left
        }
    }
}

fn convert_entity(entity: &EntityType) -> Option<Item> {
    let ink = ink_from_layer(&entity.common().layer);
    match entity {
        EntityType::Line(line) => Some(Item::Stroke(Stroke {
            ink,
            path: Path2::Line(
                P2::new(line.start.x, line.start.y),
                P2::new(line.end.x, line.end.y),
            ),
        })),
        EntityType::Circle(circle) => Some(Item::Stroke(Stroke {
            ink,
            path: Path2::Arc {
                center: P2::new(circle.center.x, circle.center.y),
                radius: circle.radius,
                from: 0.0,
                sweep: TAU,
            },
        })),
        EntityType::Arc(arc) => {
            let sweep = arc.sweep_angle();
            Some(Item::Stroke(Stroke {
                ink,
                path: Path2::Arc {
                    center: P2::new(arc.center.x, arc.center.y),
                    radius: arc.radius,
                    from: arc.start_angle,
                    sweep,
                },
            }))
        }
        EntityType::LwPolyline(poly) => {
            if poly.vertices.is_empty() {
                return None;
            }
            let has_bulge = poly.vertices.iter().any(|v| v.bulge.abs() >= 1e-12);
            if has_bulge {
                let mut pts: Vec<(P2, f64)> = poly
                    .vertices
                    .iter()
                    .map(|v| (P2::new(v.location.x, v.location.y), v.bulge))
                    .collect();
                if poly.is_closed
                    && let Some(&first) = pts.first()
                {
                    pts.push((first.0, 0.0));
                }
                Some(Item::Stroke(Stroke {
                    ink,
                    path: Path2::Bend(pts),
                }))
            } else {
                let mut pts: Vec<P2> = poly
                    .vertices
                    .iter()
                    .map(|v| P2::new(v.location.x, v.location.y))
                    .collect();
                if poly.is_closed
                    && let Some(&first) = pts.first()
                {
                    pts.push(first);
                }
                Some(Item::Stroke(Stroke {
                    ink,
                    path: Path2::Poly(pts),
                }))
            }
        }
        EntityType::Text(text) => {
            let anchor = anchor_from_text(text.horizontal_alignment);
            let pos = match text.alignment_point {
                Some(pt) if anchor != Anchor::Left => pt,
                _ => text.insertion_point,
            };
            Some(Item::Words(Words {
                at: P2::new(pos.x, pos.y),
                text: text.value.clone(),
                height: text.height,
                turn: text.rotation,
                anchor,
                ink: if ink == Ink::Outline { Ink::Text } else { ink },
            }))
        }
        EntityType::MText(mtext) => Some(Item::Words(Words {
            at: P2::new(mtext.insertion_point.x, mtext.insertion_point.y),
            text: mtext.value.clone(),
            height: mtext.height,
            turn: mtext.rotation,
            anchor: anchor_from_mtext(mtext.attachment_point),
            ink: if ink == Ink::Outline { Ink::Text } else { ink },
        })),
        _ => None,
    }
}

pub(super) fn doc_to_sheet(doc: &CadDocument) -> Sheet {
    let mut sheet = Sheet::blank(1.0);
    let max_lim = doc.header.paper_space_limits_max;
    if max_lim.x.is_finite() && max_lim.x > 0.0 && max_lim.y.is_finite() && max_lim.y > 0.0 {
        sheet.width = max_lim.x;
        sheet.height = max_lim.y;
    }
    for entity in doc.model_space_entities() {
        if let Some(item) = convert_entity(entity) {
            sheet.items.push(item);
        }
    }
    sheet
}
