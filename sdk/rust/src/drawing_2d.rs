use std::collections::{BTreeMap, BTreeSet};

use arc_compiler::air::{Dims, SemVer};
use arc_compiler::check::{compile_unit, units_to_air_dims};
use arc_compiler::eval::{EvalConfig, EvaluatedPart, Value, eval_part, extract_solid_scene};
use arc_compiler::syntax::{File, ItemKind, parse};

use crate::error::ApiError;

pub use crate::drawing_2d_svg::render_2d_sheet_svg;

const DEFAULT_DIM_OFFSET_MM: f64 = 12.0;
const MM_PER_M: f64 = 1000.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Draft2DEntity {
    Line {
        name: String,
        x0_mm: f64,
        y0_mm: f64,
        x1_mm: f64,
        y1_mm: f64,
    },
    Circle {
        name: String,
        cx_mm: f64,
        cy_mm: f64,
        r_mm: f64,
    },
    Arc {
        name: String,
        cx_mm: f64,
        cy_mm: f64,
        r_mm: f64,
        start_deg: f64,
        end_deg: f64,
    },
    LinearDim {
        label: String,
        x0_mm: f64,
        y0_mm: f64,
        x1_mm: f64,
        y1_mm: f64,
        offset_mm: f64,
    },
    DiaDim {
        label: String,
        cx_mm: f64,
        cy_mm: f64,
        r_mm: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Draft2DSheetSpec {
    pub title: String,
    pub document_id: String,
    pub standard: String,
    pub entities: Vec<Draft2DEntity>,
    pub has_3d_solid: bool,
}

pub fn extract_2d_sheet_from_source(source: &str) -> Result<Draft2DSheetSpec, ApiError> {
    let parsed = parse(source);
    if let Some(first) = parsed.errors.first() {
        return Err(ApiError::Parse {
            file: "<memory>.arcl".to_owned(),
            message: first.message.clone(),
        });
    }
    let unit = compile_unit("sheet_2d", SemVer::new(0, 1, 0), &[("sheet_2d.arcl", source)])?;
    let default_doc_id = unit.seal_id.to_string();

    let Some((root, has_3d_solid)) = eval_best_root_part(&parsed.file)? else {
        return Ok(Draft2DSheetSpec {
            title: "Untitled".to_owned(),
            document_id: default_doc_id,
            standard: "ISO".to_owned(),
            entities: Vec::new(),
            has_3d_solid: false,
        });
    };

    let standard = extract_standard(&root);
    let is_tcvn = is_tcvn_standard(&standard);
    let title = get_text(&root.fields, &["title"]).unwrap_or_else(|| root.part_name.clone());
    let document_id = get_text(&root.fields, &["document_id", "doc_id", "drawing_id"])
        .unwrap_or(default_doc_id);

    let mut entities = Vec::new();
    collect_entities_from_part(&root, is_tcvn, true, &mut entities);

    Ok(Draft2DSheetSpec {
        title,
        document_id,
        standard,
        entities,
        has_3d_solid,
    })
}

pub(crate) fn is_tcvn_standard(standard: &str) -> bool {
    standard.to_ascii_uppercase().contains("TCVN")
}

pub(crate) fn fmt_dim(val: f64, is_tcvn: bool) -> String {
    let clean = if val.abs() < 5e-4 { 0.0 } else { val };
    let text = if (clean - clean.round()).abs() < 0.005 {
        format!("{clean:.0}")
    } else {
        format!("{clean:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    if is_tcvn {
        text.replace('.', ",")
    } else {
        text
    }
}

fn eval_best_root_part(file: &File) -> Result<Option<(EvaluatedPart, bool)>, ApiError> {
    let cfg = EvalConfig::default();
    let mut candidates = Vec::new();
    let mut first_part = None;
    for item in &file.items {
        let ItemKind::Part(p) = &item.kind else {
            continue;
        };
        if first_part.is_none() {
            first_part = Some(p.name.clone());
        }
        if p.params.iter().all(|param| param.default.is_some()) {
            candidates.push(p.name.clone());
        }
    }
    if candidates.is_empty() {
        let Some(name) = first_part else {
            return Ok(None);
        };
        let part = eval_part(file, &name, &[], &cfg)?;
        let solid_count = extract_solid_scene(file, &name, &[], &cfg)
            .map(|s| s.bodies.len())
            .unwrap_or(0);
        return Ok(Some((part, solid_count > 0)));
    }

    let mut best: Option<(usize, EvaluatedPart, bool)> = None;
    for name in candidates {
        let part = eval_part(file, &name, &[], &cfg)?;
        let solid_count = extract_solid_scene(file, &name, &[], &cfg)
            .map(|s| s.bodies.len())
            .unwrap_or(0);
        let mut probe = Vec::new();
        collect_entities_from_part(&part, false, true, &mut probe);
        let score = probe.len();
        let replace = best
            .as_ref()
            .is_none_or(|(prev, _, _)| score > *prev);
        if replace {
            best = Some((score, part, solid_count > 0));
        }
    }
    Ok(best.map(|(_, p, has_solid)| (p, has_solid)))
}

fn collect_entities_from_part(
    part: &EvaluatedPart,
    is_tcvn: bool,
    is_root: bool,
    out: &mut Vec<Draft2DEntity>,
) {
    let matched = !is_root && try_emit_entity(part, is_tcvn, out);
    let mut visited_keys = BTreeSet::new();
    for (key, child) in &part.children {
        let _ = visited_keys.insert(key.as_str());
        collect_entities_from_part(child, is_tcvn, false, out);
    }
    if matched {
        return;
    }
    for (key, val) in &part.fields {
        if visited_keys.contains(key.as_str()) {
            continue;
        }
        match val {
            Value::PartInstance(inner) => collect_entities_from_part(inner, is_tcvn, false, out),
            Value::List(items) => {
                for item in items {
                    if let Value::PartInstance(inner) = item {
                        collect_entities_from_part(inner, is_tcvn, false, out);
                    }
                }
            }
            _ => {}
        }
    }
}

fn try_emit_entity(part: &EvaluatedPart, is_tcvn: bool, out: &mut Vec<Draft2DEntity>) -> bool {
    let kind = part.part_name.to_ascii_lowercase();
    let name = get_text(&part.fields, &["name"])
        .unwrap_or_else(|| part.path.rsplit('.').next().unwrap_or(&part.path).to_owned());
    let f = &part.fields;

    match kind.as_str() {
        "line2d" | "line" => {
            let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
                get_mm(f, &["x0", "x0_mm"]),
                get_mm(f, &["y0", "y0_mm"]),
                get_mm(f, &["x1", "x1_mm"]),
                get_mm(f, &["y1", "y1_mm"]),
            ) else {
                return false;
            };
            out.push(Draft2DEntity::Line {
                name,
                x0_mm: x0,
                y0_mm: y0,
                x1_mm: x1,
                y1_mm: y1,
            });
            true
        }
        "circle2d" | "circle" | "hole2d" | "hole" => {
            let Some(r_mm) = get_radius_mm(f) else {
                return false;
            };
            let cx_mm = get_mm(f, &["cx", "cx_mm", "x", "x_mm"]).unwrap_or(0.0);
            let cy_mm = get_mm(f, &["cy", "cy_mm", "y", "y_mm"]).unwrap_or(0.0);
            out.push(Draft2DEntity::Circle {
                name,
                cx_mm,
                cy_mm,
                r_mm,
            });
            if matches!(kind.as_str(), "hole2d" | "hole")
                && matches!(f.get("show_dim"), Some(Value::Bool(true)))
            {
                out.push(Draft2DEntity::DiaDim {
                    label: dia_label(f, r_mm, is_tcvn),
                    cx_mm,
                    cy_mm,
                    r_mm,
                });
            }
            true
        }
        "arc2d" | "arc" => {
            let (Some(r_mm), Some(start_deg), Some(end_deg)) = (
                get_radius_mm(f),
                get_deg(f, &["start_deg", "start", "start_angle"]),
                get_deg(f, &["end_deg", "end", "end_angle"]),
            ) else {
                return false;
            };
            out.push(Draft2DEntity::Arc {
                name,
                cx_mm: get_mm(f, &["cx", "cx_mm", "x", "x_mm"]).unwrap_or(0.0),
                cy_mm: get_mm(f, &["cy", "cy_mm", "y", "y_mm"]).unwrap_or(0.0),
                r_mm,
                start_deg,
                end_deg,
            });
            true
        }
        "plate2d" | "plate" | "rect2d" | "rect" => {
            let (Some(w), Some(h)) = (
                get_mm(f, &["width", "width_mm", "w"]),
                get_mm(f, &["height", "height_mm", "h"]),
            ) else {
                return false;
            };
            let x0 = get_mm(f, &["x0", "x0_mm"])
                .or_else(|| get_mm(f, &["cx", "cx_mm"]).map(|cx| cx - 0.5 * w))
                .unwrap_or(0.0);
            let y0 = get_mm(f, &["y0", "y0_mm"])
                .or_else(|| get_mm(f, &["cy", "cy_mm"]).map(|cy| cy - 0.5 * h))
                .unwrap_or(0.0);
            let (x1, y1) = (x0 + w, y0 + h);
            let segs = [
                ("bottom", x0, y0, x1, y0),
                ("right", x1, y0, x1, y1),
                ("top", x1, y1, x0, y1),
                ("left", x0, y1, x0, y0),
            ];
            for (suffix, ax, ay, bx, by) in segs {
                out.push(Draft2DEntity::Line {
                    name: format!("{name}_{suffix}"),
                    x0_mm: ax,
                    y0_mm: ay,
                    x1_mm: bx,
                    y1_mm: by,
                });
            }
            true
        }
        "diadim" | "dia_dim" => {
            let Some(r_mm) = get_radius_mm(f) else {
                return false;
            };
            out.push(Draft2DEntity::DiaDim {
                label: dia_label(f, r_mm, is_tcvn),
                cx_mm: get_mm(f, &["cx", "cx_mm", "x", "x_mm"]).unwrap_or(0.0),
                cy_mm: get_mm(f, &["cy", "cy_mm", "y", "y_mm"]).unwrap_or(0.0),
                r_mm,
            });
            true
        }
        "dim2d" | "lineardim" | "linear_dim" | "dim" => {
            if let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
                get_mm(f, &["x0", "x0_mm"]),
                get_mm(f, &["y0", "y0_mm"]),
                get_mm(f, &["x1", "x1_mm"]),
                get_mm(f, &["y1", "y1_mm"]),
            ) {
                let dist = (x1 - x0).hypot(y1 - y0);
                let label = get_text(f, &["label"]).unwrap_or_else(|| fmt_dim(dist, is_tcvn));
                let offset_mm =
                    get_mm(f, &["offset", "offset_mm"]).unwrap_or(DEFAULT_DIM_OFFSET_MM);
                out.push(Draft2DEntity::LinearDim {
                    label,
                    x0_mm: x0,
                    y0_mm: y0,
                    x1_mm: x1,
                    y1_mm: y1,
                    offset_mm,
                });
                return true;
            }
            if let Some(r_mm) = get_radius_mm(f) {
                out.push(Draft2DEntity::DiaDim {
                    label: dia_label(f, r_mm, is_tcvn),
                    cx_mm: get_mm(f, &["cx", "cx_mm", "x", "x_mm"]).unwrap_or(0.0),
                    cy_mm: get_mm(f, &["cy", "cy_mm", "y", "y_mm"]).unwrap_or(0.0),
                    r_mm,
                });
                return true;
            }
            false
        }
        _ => false,
    }
}

fn dia_label(fields: &BTreeMap<String, Value>, r_mm: f64, is_tcvn: bool) -> String {
    get_text(fields, &["label"]).unwrap_or_else(|| format!("Ø{}", fmt_dim(r_mm * 2.0, is_tcvn)))
}

fn extract_standard(root: &EvaluatedPart) -> String {
    get_text(&root.fields, &["standard"])
        .or_else(|| {
            root.children
                .get("sheet")
                .and_then(|s| get_text(&s.fields, &["standard"]))
        })
        .unwrap_or_else(|| "ISO".to_owned())
}

fn get_text(fields: &BTreeMap<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| match fields.get(*k) {
        Some(Value::Text(s)) => Some(s.clone()),
        _ => None,
    })
}

fn get_mm(fields: &BTreeMap<String, Value>, keys: &[&str]) -> Option<f64> {
    keys.iter()
        .find_map(|k| fields.get(*k).and_then(|v| value_to_scalar(v, Dims::LENGTH, true)))
}

fn get_deg(fields: &BTreeMap<String, Value>, keys: &[&str]) -> Option<f64> {
    keys.iter()
        .find_map(|k| fields.get(*k).and_then(|v| value_to_scalar(v, Dims::ANGLE, false)))
}

fn get_radius_mm(fields: &BTreeMap<String, Value>) -> Option<f64> {
    get_mm(fields, &["r", "r_mm", "radius", "radius_mm"])
        .or_else(|| get_mm(fields, &["d", "d_mm", "diameter", "diameter_mm"]).map(|d| 0.5 * d))
}

fn value_to_scalar(val: &Value, expected: Dims, is_length: bool) -> Option<f64> {
    match val {
        Value::Qty(q) | Value::Fitted { size: q, .. } => {
            if units_to_air_dims(q.dims) == expected {
                Some(if is_length {
                    q.base * MM_PER_M
                } else {
                    q.base.to_degrees()
                })
            } else {
                Some(q.base)
            }
        }
        Value::Int(i) => i32::try_from(*i).ok().map(f64::from),
        Value::Rational { num, den } if *den != 0 => {
            let n = i32::try_from(*num).ok().map(f64::from)?;
            let d = u32::try_from(*den).ok().map(f64::from)?;
            Some(n / d)
        }
        _ => None,
    }
}
