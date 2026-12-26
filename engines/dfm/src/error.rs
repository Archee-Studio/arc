use crate::finding::RuleId;

#[derive(Debug, thiserror::Error)]
pub enum AnalyzeError {
    #[error("the {rule} threshold {value} is not a finite, non-negative number")]
    Threshold { rule: RuleId, value: f64 },
    #[error("{what} is not a finite number: {value}")]
    NonFinite { what: &'static str, value: f64 },
    #[error("hole {feature} has diameter {diameter_mm} mm, which cannot form a depth ratio")]
    HoleDiameter { feature: String, diameter_mm: f64 },
    #[error("bend {feature} has thickness {thickness_mm} mm, which cannot form a radius ratio")]
    BendThickness { feature: String, thickness_mm: f64 },
    #[error("limit table `{table}`: {detail}")]
    Limit { table: String, detail: String },
    #[error("no cited limit for `{rule}`: {detail}")]
    LimitMissing { rule: String, detail: String },
}

pub(crate) fn finite(value: f64, what: &'static str) -> Result<(), AnalyzeError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(AnalyzeError::NonFinite { what, value })
    }
}
