use std::collections::BTreeMap;
use std::fmt;

use crate::error::GeomError;
use crate::topo::TopoId;

pub const TOPO_NAME_DOMAIN: &str = "arc.geom.topo_name.0.1.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FeatureOpKind {
    Extrude,
    Revolve,
    Loft,
    Sweep,
    Fillet,
    Chamfer,
    BooleanCut,
    BooleanUnion,
    Draft,
    SheetBend,
}

impl FeatureOpKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Extrude => "extrude",
            Self::Revolve => "revolve",
            Self::Loft => "loft",
            Self::Sweep => "sweep",
            Self::Fillet => "fillet",
            Self::Chamfer => "chamfer",
            Self::BooleanCut => "boolean_cut",
            Self::BooleanUnion => "boolean_union",
            Self::Draft => "draft",
            Self::SheetBend => "sheet_bend",
        }
    }
}

impl fmt::Display for FeatureOpKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FaceSelector {
    TopCap,
    BottomCap,
    SideWall(u32),
    BoreWall,
    FilletBlend(u32, u32),
    ChamferFace(u32),
    CutFace(u32),
}

impl FaceSelector {
    #[must_use]
    pub fn canonical_key(self) -> String {
        match self {
            Self::TopCap => "top_cap".to_owned(),
            Self::BottomCap => "bottom_cap".to_owned(),
            Self::SideWall(idx) => format!("side_wall:{idx}"),
            Self::BoreWall => "bore_wall".to_owned(),
            Self::FilletBlend(a, b) => format!("fillet_blend:{a}:{b}"),
            Self::ChamferFace(idx) => format!("chamfer_face:{idx}"),
            Self::CutFace(idx) => format!("cut_face:{idx}"),
        }
    }
}

impl fmt::Display for FaceSelector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical_key())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FeaturePath {
    pub part_path: String,
    pub feature_op: FeatureOpKind,
    pub feature_name: String,
}

impl FeaturePath {
    pub fn new(
        part_path: &str,
        feature_op: FeatureOpKind,
        feature_name: &str,
    ) -> Result<Self, GeomError> {
        validate_non_empty("part_path", part_path)?;
        validate_non_empty("feature_name", feature_name)?;
        Ok(Self {
            part_path: part_path.to_owned(),
            feature_op,
            feature_name: feature_name.to_owned(),
        })
    }

    pub fn face(&self, selector: FaceSelector) -> Result<TopoName, GeomError> {
        TopoName::new(&self.part_path, self.feature_op, &self.feature_name, selector)
    }
}

impl fmt::Display for FeaturePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}::{}::{}", self.part_path, self.feature_op, self.feature_name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TopoName {
    pub part_path: String,
    pub feature_op: FeatureOpKind,
    pub feature_name: String,
    pub selector: FaceSelector,
}

impl TopoName {
    pub fn new(
        part_path: &str,
        feature_op: FeatureOpKind,
        feature_name: &str,
        selector: FaceSelector,
    ) -> Result<Self, GeomError> {
        validate_non_empty("part_path", part_path)?;
        validate_non_empty("feature_name", feature_name)?;
        Ok(Self {
            part_path: part_path.to_owned(),
            feature_op,
            feature_name: feature_name.to_owned(),
            selector,
        })
    }

    pub fn from_path(path: FeaturePath, selector: FaceSelector) -> Result<Self, GeomError> {
        Self::new(&path.part_path, path.feature_op, &path.feature_name, selector)
    }

    #[must_use]
    pub fn feature_path(&self) -> FeaturePath {
        FeaturePath {
            part_path: self.part_path.clone(),
            feature_op: self.feature_op,
            feature_name: self.feature_name.clone(),
        }
    }

    #[must_use]
    pub fn canonical_path(&self) -> String {
        format!(
            "{}::{}::{}::{}",
            self.part_path,
            self.feature_op.as_str(),
            self.feature_name,
            self.selector.canonical_key()
        )
    }

    pub fn to_topo_id(&self) -> Result<TopoId, GeomError> {
        validate_non_empty("part_path", &self.part_path)?;
        validate_non_empty("feature_name", &self.feature_name)?;
        let mut hasher = blake3::Hasher::new();
        hash_field(&mut hasher, TOPO_NAME_DOMAIN.as_bytes())?;
        hash_field(&mut hasher, self.part_path.as_bytes())?;
        hash_field(&mut hasher, self.feature_op.as_str().as_bytes())?;
        hash_field(&mut hasher, self.feature_name.as_bytes())?;
        let sel_key = self.selector.canonical_key();
        hash_field(&mut hasher, sel_key.as_bytes())?;
        Ok(TopoId::from_bytes(*hasher.finalize().as_bytes()))
    }

    pub fn to_tag(&self) -> Result<TopoTag, GeomError> {
        let id = self.to_topo_id()?;
        Ok(TopoTag { id, name: self.clone() })
    }
}

impl fmt::Display for TopoName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical_path())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopoTag {
    pub id: TopoId,
    pub name: TopoName,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StabilityDiff {
    pub preserved: Vec<TopoTag>,
    pub broken: Vec<TopoTag>,
    pub added: Vec<TopoTag>,
}

impl StabilityDiff {
    #[must_use]
    pub fn is_fully_preserved(&self) -> bool {
        self.broken.is_empty()
    }

    #[must_use]
    pub fn preserved_ratio(&self) -> f64 {
        let total = self.preserved.len().saturating_add(self.broken.len());
        if total == 0 {
            return 1.0;
        }
        let Ok(p) = u32::try_from(self.preserved.len()) else {
            return 0.0;
        };
        let Ok(t) = u32::try_from(total) else {
            return 0.0;
        };
        f64::from(p) / f64::from(t)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TopoRegistry {
    by_id: BTreeMap<TopoId, TopoName>,
    by_name: BTreeMap<TopoName, TopoId>,
}

impl TopoRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, name: TopoName) -> Result<TopoId, GeomError> {
        let id = name.to_topo_id()?;
        if self.by_id.contains_key(&id) {
            return Err(GeomError::DuplicateTopoId(id));
        }
        let _ = self.by_name.insert(name.clone(), id);
        let _ = self.by_id.insert(id, name);
        Ok(id)
    }

    pub fn register_feature_faces(
        &mut self,
        path: &FeaturePath,
        selectors: &[FaceSelector],
    ) -> Result<Vec<TopoId>, GeomError> {
        let mut ids = Vec::with_capacity(selectors.len());
        for &selector in selectors {
            let name = path.face(selector)?;
            ids.push(self.register(name)?);
        }
        Ok(ids)
    }

    #[must_use]
    pub fn resolve_by_name(&self, name: &TopoName) -> Option<TopoId> {
        self.by_name.get(name).copied()
    }

    #[must_use]
    pub fn resolve_by_id(&self, id: TopoId) -> Option<&TopoName> {
        self.by_id.get(&id)
    }

    #[must_use]
    pub fn contains_id(&self, id: TopoId) -> bool {
        self.by_id.contains_key(&id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    pub fn entries(&self) -> impl Iterator<Item = (&TopoId, &TopoName)> {
        self.by_id.iter()
    }

    #[must_use]
    pub fn tags(&self) -> Vec<TopoTag> {
        self.by_id
            .iter()
            .map(|(&id, name)| TopoTag { id, name: name.clone() })
            .collect()
    }

    #[must_use]
    pub fn diff_stability(before: &Self, after: &Self) -> StabilityDiff {
        let mut preserved = Vec::new();
        let mut broken = Vec::new();
        let mut added = Vec::new();
        for (&id, name) in &before.by_id {
            let tag = TopoTag { id, name: name.clone() };
            if after.by_id.contains_key(&id) {
                preserved.push(tag);
            } else {
                broken.push(tag);
            }
        }
        for (&id, name) in &after.by_id {
            if !before.by_id.contains_key(&id) {
                added.push(TopoTag { id, name: name.clone() });
            }
        }
        StabilityDiff { preserved, broken, added }
    }
}

fn validate_non_empty(field: &'static str, value: &str) -> Result<(), GeomError> {
    if value.is_empty() {
        return Err(GeomError::EmptyTopoField { field });
    }
    Ok(())
}

fn hash_field(hasher: &mut blake3::Hasher, bytes: &[u8]) -> Result<(), GeomError> {
    let Ok(len) = u32::try_from(bytes.len()) else {
        return Err(GeomError::IndexOverflow);
    };
    hasher.update(&len.to_le_bytes());
    hasher.update(bytes);
    Ok(())
}
