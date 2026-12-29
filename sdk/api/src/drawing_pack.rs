use std::collections::{BTreeMap, BTreeSet};

const MIN_READABLE_MM: f64 = 4.0;
const PAPER_A4_USABLE_MM: f64 = 200.0;
const PAPER_A3_USABLE_MM: f64 = 280.0;
const PAPER_A2_USABLE_MM: f64 = 420.0;
const PAPER_A1_USABLE_MM: f64 = 620.0;

const ISO_SCALES: [(&str, f64); 4] = [
    ("1:1", 1.0),
    ("1:2", 0.5),
    ("1:5", 0.2),
    ("1:10", 0.1),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PartSource {
    Manufactured,
    Purchased,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SheetKind {
    GeneralArrangement,
    MotionDiagram,
    JointSection,
    PartDetail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PackFactCategory {
    Envelope,
    Kinematic,
    JointFit,
    Fastener,
    PartGeometry,
    FinishGdt,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SymmetryGroup {
    pub group_id: String,
    pub count: u32,
    pub angular_step_deg: f64,
    pub representative_part: String,
    pub flatten_rotation_deg: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PackPartSpec {
    pub part_id: String,
    pub name: String,
    pub source: PartSource,
    pub span_mm: f64,
    pub min_feature_mm: f64,
    pub quantity: u32,
    pub symmetry_group: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PackJointSpec {
    pub joint_id: String,
    pub name: String,
    pub parts: Vec<String>,
    pub cluster_span_mm: f64,
    pub min_feature_mm: f64,
    pub is_kinematic: bool,
    pub range_deg: Option<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RequiredFact {
    pub fact_id: String,
    pub owner: String,
    pub min_feature_mm: f64,
    pub category: PackFactCategory,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MachinePackInput {
    pub machine_name: String,
    pub overall_span_mm: f64,
    pub parts: Vec<PackPartSpec>,
    pub joints: Vec<PackJointSpec>,
    pub symmetries: Vec<SymmetryGroup>,
    pub has_kinematics: bool,
    pub facts: Vec<RequiredFact>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlannedSheet {
    pub sheet_no: u32,
    pub sheet_id: String,
    pub title: String,
    pub kind: SheetKind,
    pub paper_size: String,
    pub scale_str: String,
    pub scale_ratio: f64,
    pub folded_symmetry_label: Option<String>,
    pub flattened_angle_deg: Option<f64>,
    pub covered_facts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DrawingPackagePlan {
    pub machine_name: String,
    pub sheets: Vec<PlannedSheet>,
    pub uncovered_facts: Vec<String>,
    pub fact_coverage_pct: f64,
    pub all_facts_readable: bool,
}

pub fn plan_drawing_package(input: &MachinePackInput) -> DrawingPackagePlan {
    let mut sheets = Vec::new();
    let mut covered = BTreeSet::new();
    let mut sheet_no = 1_u32;

    let sym_by_id: BTreeMap<&str, &SymmetryGroup> = input
        .symmetries
        .iter()
        .map(|s| (s.group_id.as_str(), s))
        .collect();
    let purchased_owners = collect_purchased_owners(&input.parts);
    let primary_sym = pick_primary_symmetry(&input.symmetries);

    let ga_span = sanitize_pos(input.overall_span_mm);
    let (ga_scale_str, ga_scale_ratio) = select_ga_scale(ga_span);
    let ga_paper = select_paper_size(ga_span * ga_scale_ratio);
    let ga_facts = collect_readable_facts(&input.facts, &covered, ga_scale_ratio, |f| {
        matches!(f.category, PackFactCategory::Envelope | PackFactCategory::Fastener)
    });
    mark_covered(&ga_facts, &mut covered);
    let (ga_sym_label, ga_sym_angle) = symmetry_fields(primary_sym);
    sheets.push(PlannedSheet {
        sheet_no,
        sheet_id: format!("SH-{sheet_no:02}-GA"),
        title: format!("{} - General Arrangement", input.machine_name),
        kind: SheetKind::GeneralArrangement,
        paper_size: ga_paper,
        scale_str: ga_scale_str.to_owned(),
        scale_ratio: ga_scale_ratio,
        folded_symmetry_label: ga_sym_label,
        flattened_angle_deg: ga_sym_angle,
        covered_facts: ga_facts,
    });
    sheet_no = sheet_no.saturating_add(1);

    let emit_motion = input.has_kinematics || input.joints.iter().any(|j| j.is_kinematic);
    if emit_motion {
        let kin_min = smallest_uncovered_feature(&input.facts, &covered, |f| {
            f.category == PackFactCategory::Kinematic
        });
        let (kin_scale_str, kin_scale_ratio) = select_detail_scale(ga_span, kin_min);
        let kin_paper = select_paper_size(ga_span * kin_scale_ratio);
        let kin_facts = collect_readable_facts(&input.facts, &covered, kin_scale_ratio, |f| {
            f.category == PackFactCategory::Kinematic
        });
        mark_covered(&kin_facts, &mut covered);
        sheets.push(PlannedSheet {
            sheet_no,
            sheet_id: format!("SH-{sheet_no:02}-KIN"),
            title: format!("{} - Motion / Kinematic Diagram", input.machine_name),
            kind: SheetKind::MotionDiagram,
            paper_size: kin_paper,
            scale_str: kin_scale_str.to_owned(),
            scale_ratio: kin_scale_ratio,
            folded_symmetry_label: None,
            flattened_angle_deg: None,
            covered_facts: kin_facts,
        });
        sheet_no = sheet_no.saturating_add(1);
    }

    for joint in &input.joints {
        let matches_joint = |f: &RequiredFact| fact_belongs_to_joint(f, joint, &purchased_owners);
        let mut req_min = smallest_uncovered_feature(&input.facts, &covered, matches_joint);
        let joint_min = sanitize_pos(joint.min_feature_mm);
        if joint_min > 0.0 {
            req_min = Some(req_min.map_or(joint_min, |cur| cur.min(joint_min)));
        }
        let has_uncovered_joint_fit = input.facts.iter().any(|f| {
            !covered.contains(f.fact_id.as_str())
                && matches_joint(f)
                && matches!(f.category, PackFactCategory::JointFit | PackFactCategory::Fastener)
        });
        let unreadable_on_ga = req_min.is_some_and(|m| m * ga_scale_ratio < MIN_READABLE_MM);
        if !unreadable_on_ga && !has_uncovered_joint_fit {
            continue;
        }
        let joint_span = sanitize_pos(joint.cluster_span_mm);
        let (sec_scale_str, sec_scale_ratio) = select_section_scale(joint_span, req_min);
        let sec_paper = select_paper_size(joint_span * sec_scale_ratio);
        let sec_facts =
            collect_readable_facts(&input.facts, &covered, sec_scale_ratio, matches_joint);
        mark_covered(&sec_facts, &mut covered);
        sheets.push(PlannedSheet {
            sheet_no,
            sheet_id: format!("SH-{sheet_no:02}-SEC"),
            title: format!("{} - Joint Section", joint.name),
            kind: SheetKind::JointSection,
            paper_size: sec_paper,
            scale_str: sec_scale_str.to_owned(),
            scale_ratio: sec_scale_ratio,
            folded_symmetry_label: None,
            flattened_angle_deg: None,
            covered_facts: sec_facts,
        });
        sheet_no = sheet_no.saturating_add(1);
    }

    let mut emitted_parts = BTreeSet::new();
    for part in &input.parts {
        if part.source != PartSource::Manufactured {
            continue;
        }
        if !emitted_parts.insert(part.part_id.as_str()) {
            continue;
        }
        let matches_part = |f: &RequiredFact| f.owner == part.part_id || f.owner == part.name;
        let mut req_min = smallest_uncovered_feature(&input.facts, &covered, matches_part);
        let part_min = sanitize_pos(part.min_feature_mm);
        if req_min.is_none() && part_min > 0.0 {
            req_min = Some(part_min);
        }
        let part_span = sanitize_pos(part.span_mm);
        let (det_scale_str, det_scale_ratio) = select_detail_scale(part_span, req_min);
        let det_paper = select_paper_size(part_span * det_scale_ratio);
        let det_facts =
            collect_readable_facts(&input.facts, &covered, det_scale_ratio, matches_part);
        mark_covered(&det_facts, &mut covered);
        let part_sym = part
            .symmetry_group
            .as_deref()
            .and_then(|gid| sym_by_id.get(gid).copied())
            .filter(|s| s.count > 1);
        let (sym_label, sym_angle) = symmetry_fields(part_sym);
        sheets.push(PlannedSheet {
            sheet_no,
            sheet_id: format!("SH-{sheet_no:02}-PRT"),
            title: format!("{} - Part Detail", part.name),
            kind: SheetKind::PartDetail,
            paper_size: det_paper,
            scale_str: det_scale_str.to_owned(),
            scale_ratio: det_scale_ratio,
            folded_symmetry_label: sym_label,
            flattened_angle_deg: sym_angle,
            covered_facts: det_facts,
        });
        sheet_no = sheet_no.saturating_add(1);
    }

    let uncovered_facts: Vec<String> = input
        .facts
        .iter()
        .filter(|f| !covered.contains(f.fact_id.as_str()))
        .map(|f| f.fact_id.clone())
        .collect();
    let total = input.facts.len();
    let covered_count = total.saturating_sub(uncovered_facts.len());
    let fact_coverage_pct = if total == 0 {
        100.0
    } else {
        (count_to_f64(covered_count) / count_to_f64(total)) * 100.0
    };
    let all_facts_readable = uncovered_facts.is_empty();

    DrawingPackagePlan {
        machine_name: input.machine_name.clone(),
        sheets,
        uncovered_facts,
        fact_coverage_pct,
        all_facts_readable,
    }
}

fn collect_purchased_owners(parts: &[PackPartSpec]) -> BTreeSet<&str> {
    let mut owners = BTreeSet::new();
    for part in parts {
        if part.source == PartSource::Purchased {
            let _ = owners.insert(part.part_id.as_str());
            let _ = owners.insert(part.name.as_str());
        }
    }
    owners
}

fn fact_belongs_to_joint(
    fact: &RequiredFact,
    joint: &PackJointSpec,
    purchased_owners: &BTreeSet<&str>,
) -> bool {
    if fact.owner == joint.joint_id || fact.owner == joint.name {
        return true;
    }
    if !matches!(fact.category, PackFactCategory::JointFit | PackFactCategory::Fastener) {
        return false;
    }
    purchased_owners.contains(fact.owner.as_str())
        && joint.parts.iter().any(|p| p == &fact.owner)
}

fn pick_primary_symmetry(symmetries: &[SymmetryGroup]) -> Option<&SymmetryGroup> {
    symmetries
        .iter()
        .filter(|s| s.count > 1)
        .max_by(|a, b| {
            a.count
                .cmp(&b.count)
                .then_with(|| b.group_id.cmp(&a.group_id))
        })
}

fn symmetry_fields(sym: Option<&SymmetryGroup>) -> (Option<String>, Option<f64>) {
    match sym {
        Some(s) if s.count > 1 => (Some(format!("{}x", s.count)), Some(s.flatten_rotation_deg)),
        _ => (None, None),
    }
}

fn select_ga_scale(span_mm: f64) -> (&'static str, f64) {
    for (label, ratio) in ISO_SCALES {
        if span_mm * ratio <= PAPER_A3_USABLE_MM {
            return (label, ratio);
        }
    }
    ("1:10", 0.1)
}

fn select_section_scale(span_mm: f64, req_min_mm: Option<f64>) -> (&'static str, f64) {
    if span_mm <= PAPER_A2_USABLE_MM {
        return ("1:1", 1.0);
    }
    select_detail_scale(span_mm, req_min_mm)
}

fn select_detail_scale(span_mm: f64, req_min_mm: Option<f64>) -> (&'static str, f64) {
    let readable = |ratio: f64| req_min_mm.is_none_or(|m| m * ratio >= MIN_READABLE_MM);
    for (label, ratio) in ISO_SCALES {
        if span_mm * ratio <= PAPER_A3_USABLE_MM && readable(ratio) {
            return (label, ratio);
        }
    }
    for (label, ratio) in ISO_SCALES {
        if span_mm * ratio <= PAPER_A1_USABLE_MM && readable(ratio) {
            return (label, ratio);
        }
    }
    for (label, ratio) in ISO_SCALES {
        if span_mm * ratio <= PAPER_A1_USABLE_MM {
            return (label, ratio);
        }
    }
    ("1:10", 0.1)
}

fn select_paper_size(projected_span_mm: f64) -> String {
    if projected_span_mm <= PAPER_A4_USABLE_MM {
        "A4".to_owned()
    } else if projected_span_mm <= PAPER_A3_USABLE_MM {
        "A3".to_owned()
    } else if projected_span_mm <= PAPER_A2_USABLE_MM {
        "A2".to_owned()
    } else {
        "A1".to_owned()
    }
}

fn smallest_uncovered_feature<F>(
    facts: &[RequiredFact],
    covered: &BTreeSet<String>,
    predicate: F,
) -> Option<f64>
where
    F: Fn(&RequiredFact) -> bool,
{
    let mut best: Option<f64> = None;
    for fact in facts {
        if covered.contains(fact.fact_id.as_str()) || !predicate(fact) {
            continue;
        }
        let val = sanitize_pos(fact.min_feature_mm);
        if val > 0.0 {
            best = Some(best.map_or(val, |cur| cur.min(val)));
        }
    }
    best
}

fn collect_readable_facts<F>(
    facts: &[RequiredFact],
    covered: &BTreeSet<String>,
    scale_ratio: f64,
    predicate: F,
) -> Vec<String>
where
    F: Fn(&RequiredFact) -> bool,
{
    facts
        .iter()
        .filter(|f| {
            !covered.contains(f.fact_id.as_str())
                && predicate(f)
                && sanitize_pos(f.min_feature_mm) * scale_ratio >= MIN_READABLE_MM
        })
        .map(|f| f.fact_id.clone())
        .collect()
}

fn mark_covered(ids: &[String], covered: &mut BTreeSet<String>) {
    for id in ids {
        let _ = covered.insert(id.clone());
    }
}

fn sanitize_pos(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

fn count_to_f64(count: usize) -> f64 {
    u32::try_from(count).map_or(f64::from(u32::MAX), f64::from)
}
