use core::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WorkloadDim {
    Dim0,
    Dim1,
    Dim2,
    Dim3,
    Dim4,
}

impl WorkloadDim {
    pub const ALL: [Self; 5] = [Self::Dim0, Self::Dim1, Self::Dim2, Self::Dim3, Self::Dim4];

    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Dim0 => 0,
            Self::Dim1 => 1,
            Self::Dim2 => 2,
            Self::Dim3 => 3,
            Self::Dim4 => 4,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dim0 => "Dim0",
            Self::Dim1 => "Dim1",
            Self::Dim2 => "Dim2",
            Self::Dim3 => "Dim3",
            Self::Dim4 => "Dim4",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dim0 => "0D Spec/Laws",
            Self::Dim1 => "1D Datum/Stackup",
            Self::Dim2 => "2D Paper/Planar",
            Self::Dim3 => "3D Solid/Mesh",
            Self::Dim4 => "4D Sim/Dynamics",
        }
    }

    #[must_use]
    pub const fn requires_3d(self) -> bool {
        matches!(self, Self::Dim3 | Self::Dim4)
    }

    #[must_use]
    pub const fn requires_4d(self) -> bool {
        matches!(self, Self::Dim4)
    }
}

impl fmt::Display for WorkloadDim {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BridgeDirection {
    Lift,
    Project,
    CrossDomain,
}

impl BridgeDirection {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lift => "Lift",
            Self::Project => "Project",
            Self::CrossDomain => "CrossDomain",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BridgeFidelity {
    Exact,
    Enriched,
    LossyProjection,
}

impl BridgeFidelity {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exact => "Exact",
            Self::Enriched => "Enriched",
            Self::LossyProjection => "LossyProjection",
        }
    }

    #[must_use]
    pub const fn is_lossless(self) -> bool {
        matches!(self, Self::Exact)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DimBridge {
    pub from: WorkloadDim,
    pub to: WorkloadDim,
    pub direction: BridgeDirection,
    pub fidelity: BridgeFidelity,
    pub name: &'static str,
    pub added_or_dropped: &'static str,
}

impl DimBridge {
    #[must_use]
    pub const fn lift(
        from: WorkloadDim,
        to: WorkloadDim,
        name: &'static str,
        added: &'static str,
    ) -> Self {
        Self {
            from,
            to,
            direction: BridgeDirection::Lift,
            fidelity: BridgeFidelity::Enriched,
            name,
            added_or_dropped: added,
        }
    }

    #[must_use]
    pub const fn project(
        from: WorkloadDim,
        to: WorkloadDim,
        name: &'static str,
        dropped: &'static str,
    ) -> Self {
        Self {
            from,
            to,
            direction: BridgeDirection::Project,
            fidelity: BridgeFidelity::LossyProjection,
            name,
            added_or_dropped: dropped,
        }
    }

    #[must_use]
    pub const fn cross_domain(
        dim: WorkloadDim,
        name: &'static str,
        note: &'static str,
    ) -> Self {
        Self {
            from: dim,
            to: dim,
            direction: BridgeDirection::CrossDomain,
            fidelity: BridgeFidelity::Enriched,
            name,
            added_or_dropped: note,
        }
    }

    #[must_use]
    pub const fn is_lossless(self) -> bool {
        self.fidelity.is_lossless()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BridgeWitness {
    pub bridge: DimBridge,
    pub residual: f64,
    pub tolerance: f64,
    pub passed: bool,
    pub note: String,
}

impl BridgeWitness {
    #[must_use]
    pub fn check(
        bridge: DimBridge,
        residual: f64,
        tolerance: f64,
        note: impl Into<String>,
    ) -> Self {
        let passed = residual.is_finite()
            && tolerance.is_finite()
            && residual >= 0.0
            && tolerance > 0.0
            && residual <= tolerance;
        Self {
            bridge,
            residual,
            tolerance,
            passed,
            note: note.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkloadProfile {
    pub primary_dim: WorkloadDim,
    pub max_dim: WorkloadDim,
    pub bridges: Vec<DimBridge>,
}

impl WorkloadProfile {
    #[must_use]
    pub fn pure(dim: WorkloadDim) -> Self {
        Self {
            primary_dim: dim,
            max_dim: dim,
            bridges: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_bridge(mut self, bridge: DimBridge) -> Self {
        self.max_dim = self.max_dim.max(bridge.from).max(bridge.to);
        self.bridges.push(bridge);
        self
    }

    #[must_use]
    pub const fn is_pure_2d_or_below(&self) -> bool {
        !self.max_dim.requires_3d()
    }

    #[must_use]
    pub const fn requires_3d(&self) -> bool {
        self.max_dim.requires_3d()
    }

    #[must_use]
    pub const fn requires_4d(&self) -> bool {
        self.max_dim.requires_4d()
    }

    #[must_use]
    pub fn is_cross_dimensional(&self) -> bool {
        !self.bridges.is_empty()
    }

    #[must_use]
    pub fn has_lossy_bridge(&self) -> bool {
        self.bridges.iter().any(|b| !b.is_lossless())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BridgeDirection, BridgeFidelity, BridgeWitness, DimBridge, WorkloadDim, WorkloadProfile,
    };

    #[test]
    fn workload_dim_metadata_and_ordering() {
        assert_eq!(WorkloadDim::ALL.len(), 5);
        assert_eq!(WorkloadDim::Dim0.as_u8(), 0);
        assert_eq!(WorkloadDim::Dim1.as_u8(), 1);
        assert_eq!(WorkloadDim::Dim2.as_u8(), 2);
        assert_eq!(WorkloadDim::Dim3.as_u8(), 3);
        assert_eq!(WorkloadDim::Dim4.as_u8(), 4);
        assert!(WorkloadDim::Dim0 < WorkloadDim::Dim4);
        assert_eq!(WorkloadDim::Dim2.to_string(), "Dim2");
        assert_eq!(WorkloadDim::Dim3.label(), "3D Solid/Mesh");
        assert!(!WorkloadDim::Dim2.requires_3d());
        assert!(WorkloadDim::Dim3.requires_3d());
        assert!(!WorkloadDim::Dim3.requires_4d());
        assert!(WorkloadDim::Dim4.requires_4d());
    }

    #[test]
    fn pure_2d_profile() {
        let profile = WorkloadProfile::pure(WorkloadDim::Dim2);
        assert_eq!(profile.primary_dim, WorkloadDim::Dim2);
        assert_eq!(profile.max_dim, WorkloadDim::Dim2);
        assert!(profile.is_pure_2d_or_below());
        assert!(!profile.requires_3d());
        assert!(!profile.requires_4d());
        assert!(!profile.is_cross_dimensional());
        assert!(!profile.has_lossy_bridge());
    }

    #[test]
    fn lift_dim2_to_dim3() {
        let bridge = DimBridge::lift(
            WorkloadDim::Dim2,
            WorkloadDim::Dim3,
            "extrude_flange",
            "thickness_mm",
        );
        assert_eq!(bridge.direction, BridgeDirection::Lift);
        assert_eq!(bridge.direction.as_str(), "Lift");
        assert_eq!(bridge.fidelity, BridgeFidelity::Enriched);
        assert_eq!(bridge.fidelity.as_str(), "Enriched");
        assert!(!bridge.is_lossless());

        let profile = WorkloadProfile::pure(WorkloadDim::Dim2).with_bridge(bridge);
        assert_eq!(profile.primary_dim, WorkloadDim::Dim2);
        assert_eq!(profile.max_dim, WorkloadDim::Dim3);
        assert!(!profile.is_pure_2d_or_below());
        assert!(profile.requires_3d());
        assert!(!profile.requires_4d());
        assert!(profile.is_cross_dimensional());
        assert!(profile.has_lossy_bridge());
    }

    #[test]
    fn project_dim3_to_dim2() {
        let bridge = DimBridge::project(
            WorkloadDim::Dim3,
            WorkloadDim::Dim2,
            "ortho_section",
            "z_depth_and_hidden_faces",
        );
        assert_eq!(bridge.direction, BridgeDirection::Project);
        assert_eq!(bridge.direction.as_str(), "Project");
        assert_eq!(bridge.fidelity, BridgeFidelity::LossyProjection);
        assert_eq!(bridge.fidelity.as_str(), "LossyProjection");
        assert!(!bridge.is_lossless());

        let profile = WorkloadProfile::pure(WorkloadDim::Dim3).with_bridge(bridge);
        assert!(profile.is_cross_dimensional());
        assert!(profile.has_lossy_bridge());
        assert!(profile.requires_3d());
    }

    #[test]
    fn cross_domain_and_exact_fidelity() {
        let bridge = DimBridge::cross_domain(
            WorkloadDim::Dim3,
            "cfd_thermal_map",
            "wall_temperature_field",
        );
        assert_eq!(bridge.direction, BridgeDirection::CrossDomain);
        assert_eq!(bridge.direction.as_str(), "CrossDomain");
        assert_eq!(bridge.from, WorkloadDim::Dim3);
        assert_eq!(bridge.to, WorkloadDim::Dim3);
        assert_eq!(bridge.fidelity, BridgeFidelity::Enriched);
        assert!(BridgeFidelity::Exact.is_lossless());
        assert_eq!(BridgeFidelity::Exact.as_str(), "Exact");
    }

    #[test]
    fn bridge_witness_check_bounds() {
        let bridge = DimBridge::lift(
            WorkloadDim::Dim2,
            WorkloadDim::Dim3,
            "revolve_impeller",
            "azimuthal_sweep",
        );

        let ok = BridgeWitness::check(bridge, 0.001, 0.01, "within tolerance");
        assert!(ok.passed);
        assert_eq!(ok.note, "within tolerance");

        let exact_bound = BridgeWitness::check(bridge, 0.01, 0.01, "at tolerance");
        assert!(exact_bound.passed);

        let nan_res = BridgeWitness::check(bridge, f64::NAN, 0.01, "nan residual");
        assert!(!nan_res.passed);

        let nan_tol = BridgeWitness::check(bridge, 0.001, f64::NAN, "nan tolerance");
        assert!(!nan_tol.passed);

        let over = BridgeWitness::check(bridge, 0.02, 0.01, "over tolerance");
        assert!(!over.passed);

        let neg = BridgeWitness::check(bridge, -0.001, 0.01, "negative residual");
        assert!(!neg.passed);

        let zero_tol = BridgeWitness::check(bridge, 0.0, 0.0, "zero tolerance");
        assert!(!zero_tol.passed);

        let inf_res = BridgeWitness::check(bridge, f64::INFINITY, 0.01, "infinite residual");
        assert!(!inf_res.passed);
    }
}
