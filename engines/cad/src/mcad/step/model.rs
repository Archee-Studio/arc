use std::collections::BTreeMap;

use arc_kernel::geom::Aabb3;
use arc_kernel::mesh::TriMesh;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepEntity {
    pub id: u64,
    pub name: String,
    pub args: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepHeader {
    pub descriptions: Vec<String>,
    pub file_name: String,
    pub timestamp: String,
    pub author: String,
    pub organization: String,
    pub preprocessor_version: String,
    pub originating_system: String,
    pub authorization: String,
    pub schema: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepDocument {
    pub header: StepHeader,
    pub entities: BTreeMap<u64, StepEntity>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiftReport {
    pub lifted_entities: usize,
    pub skipped_entities: Vec<(u64, String)>,
}

use crate::mcad::error::StepError;

impl LiftReport {
    #[must_use]
    pub fn total_entities(&self) -> usize {
        self.lifted_entities.saturating_add(self.skipped_entities.len())
    }

    pub fn verify_accounting(&self, expected_total: usize) -> Result<(), StepError> {
        let sum = self
            .lifted_entities
            .checked_add(self.skipped_entities.len())
            .ok_or(StepError::IntegerOverflow { context: "step.lift_report.total" })?;
        if sum != expected_total {
            return Err(StepError::MalformedStep {
                reason: format!("lift accounting mismatch: {sum} != {expected_total}"),
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepInspection {
    pub schema: String,
    pub entity_count: usize,
    pub entity_counts: BTreeMap<String, usize>,
    pub cartesian_point_count: usize,
    pub bounds: Option<Aabb3>,
    pub solid_names: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct StepLiftResult {
    pub mesh: TriMesh,
    pub report: LiftReport,
    pub inspection: StepInspection,
}
