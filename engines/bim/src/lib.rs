use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

use arc_design::Holds::{One, Plain, Record};
use arc_design::{Answer, Design, Engine, Fault, Finding, Node, Scale, Word, word};
use serde::{Deserialize, Serialize};

const HINT: &str = "bim";
const B64: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
const STOREY_WORDS: &[Word] = &[
    word("guid", Plain("text"), "storey IFC GUID"),
    word("name", Plain("text"), "storey name"),
    word("elevation_m", Plain("number"), "elevation m"),
];
const LAYER_NAMES: &[&str] = &[
    "structure",
    "mechanical",
    "electrical",
    "plumbing",
    "fire",
    "architectural",
];
const ELEMENT_WORDS: &[Word] = &[
    word("guid", Plain("text"), "element IFC GUID"),
    word("name", Plain("text"), "element name"),
    word("ifc_class", Plain("text"), "IFC class"),
    word("layer", One(LAYER_NAMES), "discipline layer"),
    word("lod", Plain("number"), "LOD 100..=500"),
    word("storey", Plain("text"), "storey name"),
    word("bbox", Plain("list"), "AABB [x0,y0,z0,x1,y1,z1] mm"),
    word("volume_m3", Plain("number"), "volume m3"),
    word("area_m2", Plain("number"), "area m2"),
];
const MODEL_WORDS: &[Word] = &[
    word("project_guid", Plain("text"), "project IFC GUID"),
    word("project_name", Plain("text"), "project name"),
    word("site_guid", Plain("text"), "site IFC GUID"),
    word("site_name", Plain("text"), "site name"),
    word("building_guid", Plain("text"), "building IFC GUID"),
    word("building_name", Plain("text"), "building name"),
    word("storeys", Record(STOREY_WORDS), "building storeys"),
    word("elements", Record(ELEMENT_WORDS), "BIM elements"),
];
pub const WORDS: &[Word] = &[
    word("model", Record(MODEL_WORDS), "IFC4 BIM model"),
    word("clearance_m", Plain("length"), "min clearance"),
    word("target_lod", Plain("number"), "min LOD"),
    word("max_clashes", Plain("number"), "max clashes"),
];

pub const ENGINE: Engine = Engine {
    name: "bim",
    hint: HINT,
    words: WORDS,
    check,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BimError {
    InvalidLod(u16),
    InvalidClearance(String),
}

impl fmt::Display for BimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLod(lod) => write!(f, "bim LOD {lod} must be within 100..=500"),
            Self::InvalidClearance(msg) => write!(f, "bim invalid clearance: {msg}"),
        }
    }
}

impl Error for BimError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BimLayer {
    Structure,
    Mechanical,
    Electrical,
    Plumbing,
    Fire,
    Architectural,
}

impl BimLayer {
    pub const ALL: [Self; 6] = [
        Self::Structure,
        Self::Mechanical,
        Self::Electrical,
        Self::Plumbing,
        Self::Fire,
        Self::Architectural,
    ];

    #[must_use]
    pub const fn is_mep(self) -> bool {
        matches!(
            self,
            Self::Mechanical | Self::Electrical | Self::Plumbing | Self::Fire
        )
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Structure => "structure",
            Self::Mechanical => "mechanical",
            Self::Electrical => "electrical",
            Self::Plumbing => "plumbing",
            Self::Fire => "fire",
            Self::Architectural => "architectural",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BimStorey {
    pub guid: String,
    pub name: String,
    pub elevation_m: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BimElement {
    pub guid: String,
    pub name: String,
    pub ifc_class: String,
    pub layer: BimLayer,
    pub lod: u16,
    pub storey: String,
    pub bbox: [f64; 6],
    pub volume_m3: f64,
    pub area_m2: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BimModel {
    pub project_guid: String,
    pub project_name: String,
    pub site_guid: String,
    pub site_name: String,
    pub building_guid: String,
    pub building_name: String,
    pub storeys: Vec<BimStorey>,
    pub elements: Vec<BimElement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BimClashKind {
    Hard,
    Clearance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BimClashScope {
    MepVsStructure,
    MepVsMep,
    Architectural,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BimClash {
    pub guid_a: String,
    pub guid_b: String,
    pub layer_a: BimLayer,
    pub layer_b: BimLayer,
    pub scope: BimClashScope,
    pub kind: BimClashKind,
    pub overlap_mm: [f64; 3],
    pub penetration_mm: f64,
    pub clash_volume_mm3: f64,
    pub clash_volume_m3: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct QtoRow {
    pub element_count: usize,
    pub total_volume_m3: f64,
    pub total_area_m2: f64,
}

impl QtoRow {
    fn add(&mut self, vol: f64, area: f64) {
        self.element_count += 1;
        if vol.is_finite() && vol > 0.0 {
            self.total_volume_m3 += vol;
        }
        if area.is_finite() && area > 0.0 {
            self.total_area_m2 += area;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct QtoGroup {
    pub storey: String,
    pub layer: BimLayer,
    pub row: QtoRow,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct QtoReport {
    pub by_layer: BTreeMap<BimLayer, QtoRow>,
    pub by_storey: BTreeMap<String, QtoRow>,
    pub by_storey_and_layer: Vec<QtoGroup>,
    pub total: QtoRow,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LodGap {
    pub guid: String,
    pub name: String,
    pub layer: BimLayer,
    pub actual_lod: u16,
    pub target_lod: u16,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LodAudit {
    pub target_lod: u16,
    pub total_elements: usize,
    pub compliant_elements: usize,
    pub compliance_ratio: f64,
    pub below_target: Vec<LodGap>,
    pub invalid_lod: Vec<String>,
    pub pass: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct BimAudit {
    pub valid_hierarchy: bool,
    pub invalid_guids: Vec<String>,
    pub duplicate_guids: Vec<String>,
    pub orphan_elements: Vec<String>,
    pub invalid_bboxes: Vec<String>,
    pub invalid_lods: Vec<String>,
    pub issues: Vec<String>,
}

#[must_use]
pub fn is_valid_ifc_guid(guid: &str) -> bool {
    let bytes = guid.as_bytes();
    bytes.len() == 22 && bytes.iter().all(|b| B64.contains(b))
}

#[must_use]
pub fn is_valid_bbox(bbox: [f64; 6]) -> bool {
    let [x0, y0, z0, x1, y1, z1] = bbox;
    bbox.iter().all(|v| v.is_finite()) && x0 <= x1 && y0 <= y1 && z0 <= z1
}

fn check_guid(guid: &str, label: &str, seen: &mut BTreeSet<String>, audit: &mut BimAudit) {
    if !is_valid_ifc_guid(guid) {
        audit.invalid_guids.push(guid.to_owned());
        audit.issues.push(format!("{label}: invalid GUID"));
    }
    if !seen.insert(guid.to_owned()) {
        audit.duplicate_guids.push(guid.to_owned());
        audit.issues.push(format!("{label}: duplicate GUID {guid}"));
    }
}

#[must_use]
pub fn audit_bim_model(model: &BimModel) -> BimAudit {
    let mut audit = BimAudit {
        valid_hierarchy: true,
        ..BimAudit::default()
    };
    let mut seen = BTreeSet::new();
    let mut storeys = BTreeSet::new();
    if model.project_name.trim().is_empty()
        || model.site_name.trim().is_empty()
        || model.building_name.trim().is_empty()
        || model.storeys.is_empty()
    {
        audit.valid_hierarchy = false;
        audit.issues.push("incomplete spatial hierarchy".to_owned());
    }
    check_guid(&model.project_guid, "project", &mut seen, &mut audit);
    check_guid(&model.site_guid, "site", &mut seen, &mut audit);
    check_guid(&model.building_guid, "building", &mut seen, &mut audit);
    for st in &model.storeys {
        check_guid(&st.guid, &st.name, &mut seen, &mut audit);
        if !st.elevation_m.is_finite() {
            audit
                .issues
                .push(format!("{}: non-finite elevation", st.name));
        }
        storeys.insert(st.name.as_str());
    }
    for el in &model.elements {
        check_guid(&el.guid, &el.name, &mut seen, &mut audit);
        if !storeys.contains(el.storey.as_str()) {
            audit.orphan_elements.push(el.guid.clone());
            audit
                .issues
                .push(format!("{}: unknown storey {}", el.guid, el.storey));
        }
        if !is_valid_bbox(el.bbox) {
            audit.invalid_bboxes.push(el.guid.clone());
            audit.issues.push(format!("{}: invalid bbox", el.guid));
        }
        if !(100..=500).contains(&el.lod) {
            audit.invalid_lods.push(el.guid.clone());
            audit
                .issues
                .push(format!("{}: invalid LOD {}", el.guid, el.lod));
        }
        if !el.volume_m3.is_finite()
            || el.volume_m3 < 0.0
            || !el.area_m2.is_finite()
            || el.area_m2 < 0.0
        {
            audit.issues.push(format!("{}: invalid quantity", el.guid));
        }
    }
    if !audit.invalid_guids.is_empty()
        || !audit.duplicate_guids.is_empty()
        || !audit.orphan_elements.is_empty()
    {
        audit.valid_hierarchy = false;
    }
    audit
}

#[derive(Clone, Copy)]
struct SweepBox {
    idx: usize,
    layer: BimLayer,
    min: [f64; 3],
    max: [f64; 3],
    rmin: [f64; 3],
    rmax: [f64; 3],
}

fn clash_scope(a: BimLayer, b: BimLayer) -> BimClashScope {
    if (a == BimLayer::Structure && b.is_mep()) || (b == BimLayer::Structure && a.is_mep()) {
        BimClashScope::MepVsStructure
    } else if a.is_mep() && b.is_mep() {
        BimClashScope::MepVsMep
    } else {
        BimClashScope::Architectural
    }
}

fn build_clash(a: SweepBox, b: SweepBox, elements: &[BimElement]) -> Option<BimClash> {
    if a.layer == b.layer {
        return None;
    }
    let ([ax0, ay0, az0], [ax1, ay1, az1]) = (a.min, a.max);
    let ([bx0, by0, bz0], [bx1, by1, bz1]) = (b.min, b.max);
    if ay1 <= by0 || by1 <= ay0 || az1 <= bz0 || bz1 <= az0 {
        return None;
    }
    let (ox, oy, oz) = (
        ax1.min(bx1) - ax0.max(bx0),
        ay1.min(by1) - ay0.max(by0),
        az1.min(bz1) - az0.max(bz0),
    );
    if ox <= 0.0 || oy <= 0.0 || oz <= 0.0 {
        return None;
    }
    let ([rax0, ray0, raz0], [rax1, ray1, raz1]) = (a.rmin, a.rmax);
    let ([rbx0, rby0, rbz0], [rbx1, rby1, rbz1]) = (b.rmin, b.rmax);
    let hard =
        rax1 > rbx0 && rbx1 > rax0 && ray1 > rby0 && rby1 > ray0 && raz1 > rbz0 && rbz1 > raz0;
    let (ea, eb) = (elements.get(a.idx)?, elements.get(b.idx)?);
    let (ga, la, gb, lb) = if ea.guid <= eb.guid {
        (ea.guid.clone(), a.layer, eb.guid.clone(), b.layer)
    } else {
        (eb.guid.clone(), b.layer, ea.guid.clone(), a.layer)
    };
    let vol = ox * oy * oz;
    Some(BimClash {
        guid_a: ga,
        guid_b: gb,
        layer_a: la,
        layer_b: lb,
        scope: clash_scope(la, lb),
        kind: if hard {
            BimClashKind::Hard
        } else {
            BimClashKind::Clearance
        },
        overlap_mm: [ox, oy, oz],
        penetration_mm: ox.min(oy).min(oz),
        clash_volume_mm3: vol,
        clash_volume_m3: vol * 1e-9,
    })
}

#[must_use]
pub fn detect_bim_clashes(model: &BimModel, clearance_mm: f64) -> Vec<BimClash> {
    let pad = if clearance_mm.is_finite() && clearance_mm > 0.0 {
        clearance_mm * 0.5
    } else {
        0.0
    };
    let mut boxes: Vec<SweepBox> = model
        .elements
        .iter()
        .enumerate()
        .filter(|(_, el)| is_valid_bbox(el.bbox))
        .map(|(idx, el)| {
            let [x0, y0, z0, x1, y1, z1] = el.bbox;
            SweepBox {
                idx,
                layer: el.layer,
                min: [x0 - pad, y0 - pad, z0 - pad],
                max: [x1 + pad, y1 + pad, z1 + pad],
                rmin: [x0, y0, z0],
                rmax: [x1, y1, z1],
            }
        })
        .collect();
    boxes.sort_by(|a, b| {
        let ([ax, ..], [bx, ..]) = (a.min, b.min);
        ax.total_cmp(&bx)
    });
    let mut active: Vec<SweepBox> = Vec::new();
    let mut clashes: Vec<BimClash> = Vec::new();
    for item in &boxes {
        let [item_x0, ..] = item.min;
        active.retain(|c| {
            let [cx1, ..] = c.max;
            cx1 > item_x0
        });
        for cand in &active {
            if let Some(clash) = build_clash(*cand, *item, &model.elements) {
                clashes.push(clash);
            }
        }
        active.push(*item);
    }
    clashes.sort_by(|a, b| {
        a.guid_a
            .cmp(&b.guid_a)
            .then_with(|| a.guid_b.cmp(&b.guid_b))
    });
    clashes
}

#[must_use]
pub fn rollup_qto(model: &BimModel) -> QtoReport {
    let mut by_layer: BTreeMap<BimLayer, QtoRow> = BTreeMap::new();
    let mut by_storey: BTreeMap<String, QtoRow> = BTreeMap::new();
    let mut grouped: BTreeMap<(String, BimLayer), QtoRow> = BTreeMap::new();
    let mut total = QtoRow::default();
    for el in &model.elements {
        by_layer
            .entry(el.layer)
            .or_default()
            .add(el.volume_m3, el.area_m2);
        by_storey
            .entry(el.storey.clone())
            .or_default()
            .add(el.volume_m3, el.area_m2);
        grouped
            .entry((el.storey.clone(), el.layer))
            .or_default()
            .add(el.volume_m3, el.area_m2);
        total.add(el.volume_m3, el.area_m2);
    }
    let by_storey_and_layer = grouped
        .into_iter()
        .map(|((storey, layer), row)| QtoGroup { storey, layer, row })
        .collect();
    QtoReport {
        by_layer,
        by_storey,
        by_storey_and_layer,
        total,
    }
}

fn count_f64(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

pub fn audit_lod(model: &BimModel, target_lod: u16) -> Result<LodAudit, BimError> {
    if !(100..=500).contains(&target_lod) {
        return Err(BimError::InvalidLod(target_lod));
    }
    let (mut below_target, mut invalid_lod, mut compliant) = (Vec::new(), Vec::new(), 0usize);
    for el in &model.elements {
        if !(100..=500).contains(&el.lod) {
            invalid_lod.push(el.guid.clone());
        } else if el.lod < target_lod {
            below_target.push(LodGap {
                guid: el.guid.clone(),
                name: el.name.clone(),
                layer: el.layer,
                actual_lod: el.lod,
                target_lod,
            });
        } else {
            compliant += 1;
        }
    }
    let total = model.elements.len();
    let compliance_ratio = if total == 0 {
        1.0
    } else {
        count_f64(compliant) / count_f64(total)
    };
    Ok(LodAudit {
        target_lod,
        total_elements: total,
        compliant_elements: compliant,
        compliance_ratio,
        pass: below_target.is_empty() && invalid_lod.is_empty(),
        below_target,
        invalid_lod,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BimJob {
    model: BimModel,
    #[serde(default)]
    clearance_m: Option<f64>,
    #[serde(default)]
    target_lod: Option<u16>,
    #[serde(default)]
    max_clashes: Option<usize>,
}

fn run(node: &Node, answer: &mut Answer) -> Result<(), Fault> {
    let job: BimJob = node.record(HINT, Scale::Metres)?;
    let path = node.path.as_str();
    let clearance_m = job.clearance_m.unwrap_or(0.0);
    if !clearance_m.is_finite() || clearance_m < 0.0 {
        return Err(Fault {
            path: path.to_owned(),
            message: BimError::InvalidClearance("must be >= 0".to_owned()).to_string(),
            fix: "set clearance_m >= 0".to_owned(),
        });
    }
    let audit = audit_bim_model(&job.model);
    answer.findings.push(
        Finding::most(
            path,
            "bim_hierarchy",
            count_f64(audit.issues.len()),
            0.0,
            "issues",
        )
        .say(format!(
            "{} invalid guid(s), {} orphan(s)",
            audit.invalid_guids.len(),
            audit.orphan_elements.len()
        )),
    );
    let clashes = detect_bim_clashes(&job.model, clearance_m * 1e3);
    answer.findings.push(
        Finding::most(
            path,
            "bim_clashes",
            count_f64(clashes.len()),
            count_f64(job.max_clashes.unwrap_or(0)),
            "clashes",
        )
        .say(format!(
            "{} elements, {:.1} mm clearance",
            job.model.elements.len(),
            clearance_m * 1e3
        )),
    );
    if let Some(target_lod) = job.target_lod {
        let lod = audit_lod(&job.model, target_lod).map_err(|e| Fault {
            path: path.to_owned(),
            message: e.to_string(),
            fix: "set target_lod in 100..=500".to_owned(),
        })?;
        let gaps = lod.below_target.len() + lod.invalid_lod.len();
        answer.findings.push(
            Finding::most(path, "bim_lod", count_f64(gaps), 0.0, "elements")
                .say(format!("target LOD {target_lod}")),
        );
    }
    Ok(())
}

fn check(design: &Design) -> Result<Answer, Fault> {
    let mut answer = Answer::default();
    for node in design.root.walk() {
        if node.hint(HINT, "model").is_some() {
            run(node, &mut answer)?;
        } else if node.fact(HINT).is_some() {
            answer
                .skipped
                .push(format!("{} gives {HINT} no model to audit", node.path));
        }
    }
    Ok(answer)
}

#[cfg(test)]
#[path = "bim.test.rs"]
mod tests;
