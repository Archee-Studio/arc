use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StackStep {
    pub name: String,
    pub index: usize,
    pub length_mm: f64,
    pub start_mm: f64,
    pub end_mm: f64,
    pub gap_mm: f64,
    pub overlap_mm: f64,
}

pub fn compute_stack_offsets(
    items: &[(String, f64)],
    gap_mm: f64,
    overlap_mm: f64,
) -> Result<Vec<StackStep>, String> {
    if !gap_mm.is_finite() || !overlap_mm.is_finite() {
        return Err("stack gap and overlap must be finite lengths".to_owned());
    }
    if gap_mm < 0.0 || overlap_mm < 0.0 {
        return Err("stack gap and overlap must be non-negative".to_owned());
    }
    let mut out = Vec::with_capacity(items.len());
    let mut cursor = 0.0;
    for (index, (name, len)) in items.iter().enumerate() {
        if !len.is_finite() || *len < 0.0 {
            return Err(format!(
                "stack item `{name}` length must be finite and non-negative"
            ));
        }
        let shift = if index == 0 { 0.0 } else { gap_mm - overlap_mm };
        let start_mm = cursor + shift;
        let end_mm = start_mm + *len;
        out.push(StackStep {
            name: name.clone(),
            index,
            length_mm: *len,
            start_mm,
            end_mm,
            gap_mm: if index == 0 { 0.0 } else { gap_mm },
            overlap_mm: if index == 0 { 0.0 } else { overlap_mm },
        });
        cursor = end_mm;
    }
    Ok(out)
}

#[must_use]
pub fn stack_chain_summary(steps: &[StackStep]) -> (f64, Vec<String>) {
    let total = steps.last().map_or(0.0, |step| step.end_mm);
    let names = steps.iter().map(|step| step.name.clone()).collect();
    (total, names)
}
