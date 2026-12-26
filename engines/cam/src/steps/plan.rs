use crate::tables::{CellMatch, SourceRef, TableError, Tables};

use super::{
    BottomForm, CamOp, CatalogueRef, CellTool, DepthRef, Feature, Form, Hand, HoleForm, Lead,
    NUMERICAL_ABS_TOL, Placement, PlanFeature, PlanOp, StepKind, StepOp, StockEnvelope, StockState,
    TapMethod, Target, ThreadInput, ToolpathError, Workingstep, same_catalogue, same_numerical,
};

const SERIES_TABLE: &str = "threads/metric_series";

fn op_rank(op: &PlanOp) -> u8 {
    match op {
        PlanOp::Drill { .. } => 1,
        PlanOp::Chamfer { .. } => 2,
        PlanOp::Tap { .. } => 3,
        PlanOp::Assemble { .. } => 6,
        PlanOp::Unsupported { .. } => 4,
    }
}

fn order_operations(feature: &PlanFeature) -> Result<Vec<PlanOp>, ToolpathError> {
    let mut ordered = feature.operations.clone();
    ordered.sort_by_key(op_rank);
    let mut saw_drill = false;
    for op in &ordered {
        match op {
            PlanOp::Drill { .. } => saw_drill = true,
            PlanOp::Tap { .. } if !saw_drill => {
                return Err(ToolpathError::Invalid(format!(
                    "{}: drill before tap or ream",
                    feature.label()
                )));
            }
            _ => {}
        }
    }
    Ok(ordered)
}

fn cone_height(diameter: f64, angle_deg: f64) -> f64 {
    diameter / 2.0 / (angle_deg.to_radians() / 2.0).tan()
}

fn point_height(tables: &Tables, diameter: f64, bottom: &BottomForm) -> Result<f64, ToolpathError> {
    match bottom {
        BottomForm::Flat => Ok(0.0),
        BottomForm::Cone { tip_angle } => Ok(cone_height(diameter, *tip_angle)),
        BottomForm::Spherical => Ok(diameter / 2.0),
        BottomForm::Tool { tool_ref } => {
            let row = tables.table(&tool_ref.table)?.labelled(&tool_ref.key)?;
            let angle = row.number("included_angle_deg")?;
            Ok(cone_height(diameter, angle))
        }
    }
}

fn select_tool(
    target: &Target,
    kind: StepKind,
    diameter: f64,
    angle: Option<f64>,
    pitch: Option<f64>,
) -> Result<&CellTool, ToolpathError> {
    let mut matches = target.tools.iter().filter(|tool| {
        if tool.kind != kind {
            return false;
        }
        let diam_ok = match kind {
            StepKind::Chamfer => tool.diameter >= diameter,
            StepKind::Drill | StepKind::Tap => same_catalogue(tool.diameter, diameter),
        };
        let angle_ok = angle.is_none_or(|wanted| {
            tool.angle
                .is_some_and(|actual| same_catalogue(actual, wanted))
        });
        let pitch_ok = pitch.is_none_or(|wanted| {
            tool.pitch
                .is_some_and(|actual| same_catalogue(actual, wanted))
        });
        diam_ok && angle_ok && pitch_ok
    });
    let first = matches.next();
    let second = matches.next();
    match (first, second) {
        (Some(tool), None) => Ok(tool),
        _ => Err(ToolpathError::Invalid(format!(
            "target needs exactly one {} tool for {diameter} mm",
            kind.as_str()
        ))),
    }
}

fn tap_method_str(method: TapMethod) -> &'static str {
    match method {
        TapMethod::Cut => "cut",
        TapMethod::Form => "form",
    }
}

fn lead_str(lead: Lead) -> &'static str {
    match lead {
        Lead::A => "A",
        Lead::B => "B",
        Lead::C => "C",
    }
}

fn thread_size_by_ref(tables: &Tables, reference: &CatalogueRef) -> Result<(f64, f64), TableError> {
    let row = tables.table(&reference.table)?.labelled(&reference.key)?;
    Ok((row.number("diameter_mm")?, row.number("pitch_mm")?))
}

fn thread_ref_by_size(
    tables: &Tables,
    diameter: f64,
    pitch: f64,
) -> Result<(CatalogueRef, SourceRef), TableError> {
    let row = tables.table(SERIES_TABLE)?.best(&[
        ("diameter_mm", CellMatch::Number(diameter)),
        ("pitch_mm", CellMatch::Number(pitch)),
    ])?;
    Ok((
        CatalogueRef {
            table: SERIES_TABLE.to_owned(),
            key: row.source.row.clone(),
        },
        row.source.clone(),
    ))
}

struct DerivedDrill {
    diameter: f64,
    cylinder: Option<f64>,
    tip: Option<f64>,
}

struct DerivedTap {
    diameter: f64,
    pitch: f64,
    full_thread: f64,
    lead: f64,
    required_cylinder: Option<f64>,
}

fn derive_drills_and_tap(
    feature: &PlanFeature,
    ordered: &[PlanOp],
    tables: &Tables,
) -> Result<(Vec<DerivedDrill>, Option<DerivedTap>), ToolpathError> {
    let bottom = match &feature.hole {
        Some(HoleForm::Blind { bottom }) => Some(bottom),
        _ => None,
    };
    let mut drills = Vec::new();
    for op in ordered {
        if let PlanOp::Drill {
            diameter,
            depth,
            depth_ref,
            ..
        } = op
        {
            if let Some(bottom) = bottom {
                let pt = point_height(tables, *diameter, bottom)?;
                let (cylinder, tip) = match depth_ref {
                    DepthRef::Cylinder => (*depth, *depth + pt),
                    DepthRef::Tip => (*depth - pt, *depth),
                };
                drills.push(DerivedDrill {
                    diameter: *diameter,
                    cylinder: Some(cylinder),
                    tip: Some(tip),
                });
            } else {
                drills.push(DerivedDrill {
                    diameter: *diameter,
                    cylinder: None,
                    tip: None,
                });
            }
        }
    }
    let tap = ordered.iter().find_map(|op| match op {
        PlanOp::Tap {
            method,
            lead,
            full_depth,
        } => Some((*method, *lead, *full_depth)),
        _ => None,
    });
    let Some((method, lead, _)) = tap else {
        return Ok((drills, None));
    };
    let Some(thread) = &feature.thread else {
        return Ok((drills, None));
    };
    if !thread.internal {
        return Ok((drills, None));
    }
    let (d, pitch) = thread_size_by_ref(tables, &thread.designation)?;
    let tap_table = match method {
        TapMethod::Form => "threads/tap_drill_form",
        TapMethod::Cut => "threads/tap_drill",
    };
    let _drill_row = tables.table(tap_table)?.best(&[
        ("diameter_mm", CellMatch::Number(d)),
        ("pitch_mm", CellMatch::Number(pitch)),
        ("method", CellMatch::Text(tap_method_str(method))),
    ])?;
    let lead_row = tables
        .table("threads/tap_lead")?
        .best(&[("form", CellMatch::Text(lead_str(lead)))])?;
    let lead_mm = pitch * lead_row.number("max_pitch_count")?;
    let required_cylinder = if bottom.is_some() {
        let clearance_row = tables
            .table("threads/tap_clearance")?
            .best(&[("hole", CellMatch::Text("blind"))])?;
        let clearance_mm = pitch * clearance_row.number("clearance_pitch_count")?;
        if clearance_mm < 0.0 {
            return Err(ToolpathError::Invalid(
                "tap clearance cannot be negative".to_owned(),
            ));
        }
        Some(thread.full_length + lead_mm + clearance_mm)
    } else {
        None
    };
    Ok((
        drills,
        Some(DerivedTap {
            diameter: d,
            pitch,
            full_thread: thread.full_length,
            lead: lead_mm,
            required_cylinder,
        }),
    ))
}

pub fn plan_feature(
    feature: &PlanFeature,
    stock: &StockEnvelope,
    target: &Target,
    tables: &Tables,
) -> Result<Vec<Workingstep>, ToolpathError> {
    stock.validate()?;
    target.validate()?;
    if feature.part != stock.part || feature.sources.is_empty() || feature.id.is_empty() {
        return Err(ToolpathError::Invalid(
            "toolpath requires a sourced feature on the selected stock".to_owned(),
        ));
    }
    let label = feature.label();
    let Some(placement) = feature.placement else {
        return Err(ToolpathError::Invalid(format!("{label} has no placement")));
    };
    let [x, y, z] = placement.origin;
    let [ax, ay, az] = placement.axis;
    if !(ax.is_finite()
        && ax.abs() == 0.0
        && ay.is_finite()
        && ay.abs() == 0.0
        && az.is_finite()
        && az < 0.0
        && same_numerical(z, stock.top))
    {
        return Err(ToolpathError::Invalid(format!(
            "{label} must cut down from the stock top"
        )));
    }
    let ordered = order_operations(feature)?;
    let (drills, tapped) = derive_drills_and_tap(feature, &ordered, tables)?;
    let [bore] = drills.as_slice() else {
        return Err(ToolpathError::Invalid(format!(
            "{label} requires one drill and a hole form"
        )));
    };
    if feature.hole.is_none() {
        return Err(ToolpathError::Invalid(format!(
            "{label} requires one drill and a hole form"
        )));
    }
    if let Some(ref tap_spans) = tapped
        && let (Some(required), Some(cylinder)) = (tap_spans.required_cylinder, bore.cylinder)
        && (!cylinder.is_finite() || !required.is_finite() || cylinder < required)
    {
        return Err(ToolpathError::Invalid(format!(
            "{label}: drill to {required}: cylinder {cylinder} is short"
        )));
    }
    let mut cutting: Vec<StepOp> = Vec::with_capacity(ordered.len());
    for op in &ordered {
        match op {
            PlanOp::Drill {
                diameter,
                depth,
                depth_ref,
                point_angle,
                wall_taper,
            } => cutting.push(StepOp::Drill {
                diameter: *diameter,
                depth: *depth,
                depth_ref: *depth_ref,
                point_angle: *point_angle,
                wall_taper: *wall_taper,
            }),
            PlanOp::Chamfer { size, angle } => cutting.push(StepOp::Chamfer {
                size: *size,
                angle: *angle,
            }),
            PlanOp::Tap {
                method,
                lead,
                full_depth,
            } => cutting.push(StepOp::Tap {
                method: *method,
                lead: *lead,
                full_depth: *full_depth,
            }),
            PlanOp::Assemble { .. } => {}
            PlanOp::Unsupported { name } => {
                return Err(ToolpathError::Invalid(format!(
                    "{label}: unsupported toolpath operation {name}"
                )));
            }
        }
    }
    let kinds: Vec<StepKind> = cutting
        .iter()
        .map(|op| match op {
            StepOp::Drill { .. } => StepKind::Drill,
            StepOp::Chamfer { .. } => StepKind::Chamfer,
            StepOp::Tap { .. } => StepKind::Tap,
        })
        .collect();
    if !matches!(
        kinds.as_slice(),
        [StepKind::Drill]
            | [StepKind::Drill, StepKind::Chamfer]
            | [StepKind::Drill, StepKind::Chamfer, StepKind::Tap]
    ) {
        return Err(ToolpathError::Invalid(format!(
            "{label}: expected drill, chamfer, then tap"
        )));
    }
    let through = matches!(feature.hole, Some(HoleForm::Through));
    let mut state = StockState::default();
    let mut steps = Vec::with_capacity(cutting.len());
    for op in cutting {
        let (kind, diameter, depth, pitch, tool, after) = match &op {
            StepOp::Drill {
                depth: op_depth, ..
            } => {
                let diameter = bore.diameter;
                let depth = bore.tip.unwrap_or(*op_depth);
                let tool = select_tool(target, StepKind::Drill, diameter, None, None)?;
                let after = StockState {
                    pilot_depth: depth,
                    mouth_diameter: diameter,
                    full_thread: 0.0,
                };
                (StepKind::Drill, diameter, depth, None, tool, after)
            }
            StepOp::Chamfer { size, angle } => {
                if !(*angle > 0.0 && *angle < 90.0) {
                    return Err(ToolpathError::Invalid(format!(
                        "{label}: chamfer angle must be below 90 degrees"
                    )));
                }
                let diameter = state.mouth_diameter + 2.0 * *size;
                let tool = select_tool(
                    target,
                    StepKind::Chamfer,
                    diameter,
                    Some(2.0 * *angle),
                    None,
                )?;
                let depth = diameter / (2.0 * angle.to_radians().tan());
                let after = StockState {
                    pilot_depth: state.pilot_depth,
                    mouth_diameter: diameter,
                    full_thread: 0.0,
                };
                (StepKind::Chamfer, diameter, depth, None, tool, after)
            }
            StepOp::Tap { full_depth, .. } => {
                let Some(thread) = &feature.thread else {
                    return Err(ToolpathError::Invalid(format!(
                        "{label} requires a right-hand internal thread"
                    )));
                };
                if !thread.internal || thread.hand == Hand::Left {
                    return Err(ToolpathError::Invalid(format!(
                        "{label} requires a right-hand internal thread"
                    )));
                }
                let Some(tap_spans) = &tapped else {
                    return Err(ToolpathError::Invalid(format!("{label} has no tap spans")));
                };
                if !same_catalogue(*full_depth, tap_spans.full_thread) {
                    return Err(ToolpathError::Invalid(format!(
                        "{label} has conflicting full thread depths"
                    )));
                }
                let tool = select_tool(
                    target,
                    StepKind::Tap,
                    tap_spans.diameter,
                    None,
                    Some(tap_spans.pitch),
                )?;
                let depth = tap_spans.full_thread + tap_spans.lead;
                let after = StockState {
                    pilot_depth: state.pilot_depth,
                    mouth_diameter: state.mouth_diameter,
                    full_thread: tap_spans.full_thread,
                };
                (
                    StepKind::Tap,
                    tap_spans.diameter,
                    depth,
                    Some(tap_spans.pitch),
                    tool,
                    after,
                )
            }
        };
        let feed = pitch.map_or(tool.feed, |p| f64::from(tool.rpm) * p);
        steps.push(Workingstep {
            feature: feature.id.clone(),
            operation: op,
            kind,
            x,
            y,
            depth,
            swept_diameter: diameter,
            pitch,
            through,
            tool: tool.clone(),
            feed,
            before: state,
            after,
        });
        state = after;
    }
    Ok(steps)
}

pub fn resolve_feature(
    part: &str,
    feature: &Feature,
    tables: &Tables,
) -> Result<PlanFeature, ToolpathError> {
    let mut sources = Vec::with_capacity(feature.operations.len());
    let mut operations = Vec::with_capacity(feature.operations.len());
    let mut tap_info: Option<(f64, f64, f64)> = None;
    let mut drill_angle: Option<f64> = None;
    for sourced in &feature.operations {
        let row = tables
            .table(&sourced.source.table)?
            .labelled(&sourced.source.row)?;
        sources.push(row.source.clone());
        match &sourced.operation {
            CamOp::Drill {
                diameter,
                depth,
                depth_ref,
                point_angle,
                wall_taper,
            } => {
                if drill_angle.is_none() {
                    drill_angle = Some(*point_angle);
                }
                operations.push(PlanOp::Drill {
                    diameter: *diameter,
                    depth: *depth,
                    depth_ref: *depth_ref,
                    point_angle: *point_angle,
                    wall_taper: *wall_taper,
                });
            }
            CamOp::Chamfer { size, angle } => operations.push(PlanOp::Chamfer {
                size: *size,
                angle: *angle,
            }),
            CamOp::Tap {
                diameter,
                pitch,
                full_depth,
                lead,
                method,
            } => {
                tap_info = Some((*diameter, *pitch, *full_depth));
                operations.push(PlanOp::Tap {
                    method: *method,
                    lead: *lead,
                    full_depth: *full_depth,
                });
            }
            CamOp::Assemble { step } => operations.push(PlanOp::Assemble { step: step.clone() }),
            CamOp::Pocket { .. } => operations.push(PlanOp::Unsupported {
                name: "pocket".to_owned(),
            }),
            CamOp::Other { kind } => operations.push(PlanOp::Unsupported { name: kind.clone() }),
        }
    }
    let thread = if let Some((d, pitch, full_depth)) = tap_info {
        let (designation, series_ref) = thread_ref_by_size(tables, d, pitch)?;
        if !sources.contains(&series_ref) {
            sources.push(series_ref);
        }
        Some(ThreadInput {
            designation,
            internal: true,
            hand: Hand::Right,
            full_length: full_depth,
        })
    } else {
        None
    };
    let hole = match (feature.form, drill_angle) {
        (Form::Through, Some(_)) => Some(HoleForm::Through),
        (Form::Blind, Some(angle)) => {
            let bottom = if (angle - 180.0).abs() <= NUMERICAL_ABS_TOL {
                BottomForm::Flat
            } else {
                BottomForm::Cone { tip_angle: angle }
            };
            Some(HoleForm::Blind { bottom })
        }
        _ => None,
    };
    Ok(PlanFeature {
        id: feature.id.clone(),
        part: part.to_owned(),
        placement: Some(Placement {
            origin: feature.origin,
            axis: feature.axis,
        }),
        hole,
        thread,
        operations,
        sources,
    })
}
