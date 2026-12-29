use crate::units::realm::{BridgeWitness, DimBridge, WorkloadDim, WorkloadProfile};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lift2To3Kind {
    Extrude,
    Revolve,
    Sweep,
    Loft,
    SheetMetalBend,
}

impl Lift2To3Kind {
    pub const ALL: [Self; 5] = [
        Self::Extrude,
        Self::Revolve,
        Self::Sweep,
        Self::Loft,
        Self::SheetMetalBend,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Extrude => "extrude",
            Self::Revolve => "revolve",
            Self::Sweep => "sweep",
            Self::Loft => "loft",
            Self::SheetMetalBend => "sheet_metal_bend",
        }
    }

    #[must_use]
    pub const fn added_info(self) -> &'static str {
        match self {
            Self::Extrude => "depth and draft angle",
            Self::Revolve => "revolution axis and sweep angle",
            Self::Sweep => "3D path curve and moving frame",
            Self::Loft => "multi-section blend topology and spacing",
            Self::SheetMetalBend => "bend radius, bend angle, and K-factor",
        }
    }

    #[must_use]
    pub const fn bridge(self) -> DimBridge {
        DimBridge::lift(
            WorkloadDim::Dim2,
            WorkloadDim::Dim3,
            self.as_str(),
            self.added_info(),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Project3To2Kind {
    Orthographic,
    SectionCut,
    PlanarSlice,
    FlatPattern,
}

impl Project3To2Kind {
    pub const ALL: [Self; 4] = [
        Self::Orthographic,
        Self::SectionCut,
        Self::PlanarSlice,
        Self::FlatPattern,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Orthographic => "orthographic",
            Self::SectionCut => "section_cut",
            Self::PlanarSlice => "planar_slice",
            Self::FlatPattern => "flat_pattern",
        }
    }

    #[must_use]
    pub const fn dropped_info(self) -> &'static str {
        match self {
            Self::Orthographic => "depth along view ray",
            Self::SectionCut => "occluded exterior and interior outside section plane",
            Self::PlanarSlice => "off-plane volume and thickness",
            Self::FlatPattern => "3D bend curvature and flange orientation",
        }
    }

    #[must_use]
    pub const fn bridge(self) -> DimBridge {
        DimBridge::project(
            WorkloadDim::Dim3,
            WorkloadDim::Dim2,
            self.as_str(),
            self.dropped_info(),
        )
    }
}

#[must_use]
pub fn profile_2d_workload() -> WorkloadProfile {
    WorkloadProfile::pure(WorkloadDim::Dim2)
}

#[must_use]
pub fn lifted_solid_workload(kind: Lift2To3Kind) -> WorkloadProfile {
    WorkloadProfile::pure(WorkloadDim::Dim2).with_bridge(kind.bridge())
}

#[must_use]
pub fn projected_drawing_workload(kind: Project3To2Kind) -> WorkloadProfile {
    WorkloadProfile::pure(WorkloadDim::Dim3).with_bridge(kind.bridge())
}

#[must_use]
pub fn verify_area_preservation_witness(
    kind: Project3To2Kind,
    expected_area: f64,
    projected_area: f64,
    rel_tol: f64,
) -> BridgeWitness {
    let denom = expected_area.abs().max(1.0);
    let residual = (projected_area - expected_area).abs() / denom;
    let note = if residual.is_finite()
        && rel_tol.is_finite()
        && residual >= 0.0
        && rel_tol > 0.0
        && residual <= rel_tol
    {
        "area preserved within relative tolerance"
    } else {
        "area preservation residual exceeds relative tolerance"
    };
    BridgeWitness::check(kind.bridge(), residual, rel_tol, note)
}

#[cfg(test)]
mod tests {
    use crate::units::realm::{BridgeDirection, BridgeFidelity, WorkloadDim};

    use super::{
        lifted_solid_workload, profile_2d_workload, projected_drawing_workload,
        verify_area_preservation_witness, Lift2To3Kind, Project3To2Kind,
    };

    #[test]
    fn profile_2d_is_pure_2d_or_below() {
        let profile = profile_2d_workload();
        assert_eq!(profile.primary_dim, WorkloadDim::Dim2);
        assert_eq!(profile.max_dim, WorkloadDim::Dim2);
        assert!(profile.is_pure_2d_or_below());
        assert!(!profile.requires_3d());
        assert!(!profile.has_lossy_bridge());
        assert!(!profile.is_cross_dimensional());
    }

    #[test]
    fn every_lift_kind_enriches_to_3d() {
        for kind in Lift2To3Kind::ALL {
            let bridge = kind.bridge();
            assert_eq!(bridge.from, WorkloadDim::Dim2);
            assert_eq!(bridge.to, WorkloadDim::Dim3);
            assert_eq!(bridge.direction, BridgeDirection::Lift);
            assert_eq!(bridge.fidelity, BridgeFidelity::Enriched);
            assert_eq!(bridge.name, kind.as_str());
            assert_eq!(bridge.added_or_dropped, kind.added_info());
            assert!(!bridge.added_or_dropped.is_empty());

            let profile = lifted_solid_workload(kind);
            assert_eq!(profile.primary_dim, WorkloadDim::Dim2);
            assert_eq!(profile.max_dim, WorkloadDim::Dim3);
            assert!(profile.requires_3d());
            assert!(!profile.is_pure_2d_or_below());
            assert!(profile.is_cross_dimensional());
        }
    }

    #[test]
    fn every_project_kind_is_lossy_projection() {
        for kind in Project3To2Kind::ALL {
            let bridge = kind.bridge();
            assert_eq!(bridge.from, WorkloadDim::Dim3);
            assert_eq!(bridge.to, WorkloadDim::Dim2);
            assert_eq!(bridge.direction, BridgeDirection::Project);
            assert_eq!(bridge.fidelity, BridgeFidelity::LossyProjection);
            assert_eq!(bridge.name, kind.as_str());
            assert_eq!(bridge.added_or_dropped, kind.dropped_info());
            assert!(!bridge.added_or_dropped.is_empty());

            let profile = projected_drawing_workload(kind);
            assert_eq!(profile.primary_dim, WorkloadDim::Dim3);
            assert_eq!(profile.max_dim, WorkloadDim::Dim3);
            assert!(profile.requires_3d());
            assert!(profile.has_lossy_bridge());
            assert!(profile.is_cross_dimensional());
        }
    }

    #[test]
    fn area_preservation_witness_pass_and_fail() {
        let within = verify_area_preservation_witness(
            Project3To2Kind::PlanarSlice,
            100.0,
            100.4,
            0.005,
        );
        assert!(within.passed);
        assert_eq!(within.bridge.fidelity, BridgeFidelity::LossyProjection);
        assert!((within.residual - 0.004).abs() < 1e-12);

        let outside = verify_area_preservation_witness(
            Project3To2Kind::FlatPattern,
            100.0,
            102.0,
            0.01,
        );
        assert!(!outside.passed);
        assert!((outside.residual - 0.02).abs() < 1e-12);

        let small_area = verify_area_preservation_witness(
            Project3To2Kind::SectionCut,
            0.25,
            0.255,
            0.01,
        );
        assert!(small_area.passed);
        assert!((small_area.residual - 0.005).abs() < 1e-12);

        let nan_case = verify_area_preservation_witness(
            Project3To2Kind::Orthographic,
            10.0,
            f64::NAN,
            0.01,
        );
        assert!(!nan_case.passed);
    }
}
