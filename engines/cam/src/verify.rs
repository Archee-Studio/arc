mod envelope;
mod pocket;

use std::collections::BTreeSet;

use crate::steps::{
    StepKind, StockEnvelope, StockState, Target, ToolpathError, Workingstep, same_catalogue,
};

pub use pocket::{PocketCheck, verify_pocket};

const fn next_kind(kind: StepKind) -> Option<StepKind> {
    match kind {
        StepKind::Drill => Some(StepKind::Chamfer),
        StepKind::Chamfer => Some(StepKind::Tap),
        StepKind::Tap => None,
    }
}

#[must_use]
pub fn verify_all(
    steps: &[Workingstep],
    stock: &StockEnvelope,
    target: &Target,
) -> Vec<ToolpathError> {
    let mut errors = Vec::new();
    if steps.is_empty() {
        errors.push(ToolpathError::Invalid("no workingsteps to emit".to_owned()));
        return errors;
    }
    if let Err(error) = stock.validate() {
        errors.push(error);
    }
    if let Err(error) = target.validate() {
        errors.push(error);
    }
    if target.clearance < target.retract {
        errors.push(ToolpathError::Invalid(
            "the safety plane is below the retract plane".to_owned(),
        ));
    }
    let mut previous: Option<&Workingstep> = None;
    let mut finished: BTreeSet<&str> = BTreeSet::new();
    let empty_state = StockState::default();
    for step in steps {
        let same_feature = previous.is_some_and(|prev| prev.feature == step.feature);
        if !same_feature {
            if let Some(prev) = previous {
                finished.insert(prev.feature.as_str());
            }
            if finished.contains(step.feature.as_str())
                || step.kind != StepKind::Drill
                || step.before != empty_state
            {
                errors.push(ToolpathError::Invalid(format!(
                    "{}: workingsteps must start with drill",
                    step.feature
                )));
            }
        } else if let Some(prev) = previous
            && (next_kind(prev.kind) != Some(step.kind) || prev.after != step.before)
        {
            errors.push(ToolpathError::Invalid(format!(
                "{}: expected drill, chamfer, then tap",
                step.feature
            )));
        }
        let values = [step.x, step.y, step.depth, step.feed, step.swept_diameter];
        if !values.into_iter().all(f64::is_finite) {
            errors.push(ToolpathError::Invalid(format!(
                "{}: a workingstep contains a non-finite value",
                step.feature
            )));
        }
        if !target.tools.contains(&step.tool) || step.kind != step.tool.kind {
            errors.push(ToolpathError::Invalid(format!(
                "{}: tool is not in the target",
                step.feature
            )));
        }
        if !(step.depth > 0.0 && step.depth <= step.tool.reach) {
            errors.push(ToolpathError::Invalid(format!(
                "{}: tool cannot reach its depth",
                step.feature
            )));
        }
        if !(step.feed > 0.0 && step.feed <= target.max_feed) || step.tool.rpm > target.max_rpm {
            errors.push(ToolpathError::Invalid(format!(
                "{}: target feed or spindle speed limit exceeded",
                step.feature
            )));
        }
        if same_feature
            && previous.is_some_and(|prev| {
                (prev.x - step.x).abs() > crate::steps::NUMERICAL_ABS_TOL
                    || (prev.y - step.y).abs() > crate::steps::NUMERICAL_ABS_TOL
            })
        {
            errors.push(ToolpathError::Invalid(format!(
                "{}: workingstep moved off the pilot",
                step.feature
            )));
        }
        let chamfer = step.kind == StepKind::Chamfer;
        if (chamfer && step.swept_diameter > step.tool.diameter)
            || (!chamfer && !same_catalogue(step.swept_diameter, step.tool.diameter))
        {
            errors.push(ToolpathError::Invalid(format!(
                "{}: cutting width disagrees with the tool",
                step.feature
            )));
        }
        if step.kind == StepKind::Tap {
            let pitch_ok = step
                .pitch
                .is_some_and(|pitch| same_catalogue(step.feed, f64::from(step.tool.rpm) * pitch));
            if !pitch_ok {
                errors.push(ToolpathError::Invalid(format!(
                    "{}: tapping feed must match the thread pitch",
                    step.feature
                )));
            }
        }
        let depth_limit = stock.thickness
            + if step.through {
                stock.exit_clearance
            } else {
                0.0
            };
        if step.depth > depth_limit || (!step.through && step.depth >= stock.thickness) {
            errors.push(ToolpathError::Invalid(format!(
                "{}: operation exceeds the stock depth envelope",
                step.feature
            )));
        }
        if step.kind == StepKind::Tap && !step.through && step.depth > step.before.pilot_depth {
            errors.push(ToolpathError::Invalid(format!(
                "{}: tap would bottom in the pilot",
                step.feature
            )));
        }
        let radius = if chamfer {
            step.swept_diameter
        } else {
            envelope::width(step.swept_diameter, step.tool.diameter)
        } / 2.0;
        if !envelope::fits(stock.x_min, stock.x_max, step.x, radius)
            || !envelope::fits(stock.y_min, stock.y_max, step.y, radius)
        {
            errors.push(ToolpathError::Invalid(format!(
                "{}: the cutter crosses the stock side envelope",
                step.feature
            )));
        }
        previous = Some(step);
    }
    errors
}

pub fn verify(
    steps: &[Workingstep],
    stock: &StockEnvelope,
    target: &Target,
) -> Result<(), ToolpathError> {
    match verify_all(steps, stock, target).into_iter().next() {
        Some(error) => Err(error),
        None => Ok(()),
    }
}
