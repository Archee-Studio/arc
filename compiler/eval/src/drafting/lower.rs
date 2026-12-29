use std::collections::BTreeMap;

use crate::drafting::parse::parse_cad_fields;
use crate::value::{EvaluatedPart, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DraftPartKind {
    Cast,
    Turned,
    Toothed,
    Worm,
    WormWheel,
    Bevel,
    Bearing,
    Seal,
    Fastener,
    Pin,
    Key,
    Washer,
    #[default]
    Part,
}

impl DraftPartKind {
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        let lower = name.trim().to_ascii_lowercase();
        match lower.as_str() {
            "cast" => Some(Self::Cast),
            "turned" => Some(Self::Turned),
            "toothed" | "gear" => Some(Self::Toothed),
            "worm" => Some(Self::Worm),
            "worm_wheel" | "wormwheel" | "worm-wheel" => Some(Self::WormWheel),
            "bevel" => Some(Self::Bevel),
            "bearing" => Some(Self::Bearing),
            "seal" => Some(Self::Seal),
            "fastener" | "bolt" | "screw" | "nut" => Some(Self::Fastener),
            "pin" => Some(Self::Pin),
            "key" => Some(Self::Key),
            "washer" => Some(Self::Washer),
            "part" => Some(Self::Part),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cast => "cast",
            Self::Turned => "turned",
            Self::Toothed => "toothed",
            Self::Worm => "worm",
            Self::WormWheel => "worm_wheel",
            Self::Bevel => "bevel",
            Self::Bearing => "bearing",
            Self::Seal => "seal",
            Self::Fastener => "fastener",
            Self::Pin => "pin",
            Self::Key => "key",
            Self::Washer => "washer",
            Self::Part => "part",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HexHint {
    pub across_flats_m: f64,
    pub double_chamfered: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadHint {
    pub spec_name: Option<String>,
    pub major_d_m: Option<f64>,
    pub pitch_m: Option<f64>,
    pub length_m: Option<f64>,
    pub internal: bool,
    pub blind_cone: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HelixHint {
    pub slant_rad: f64,
    pub is_worm: bool,
    pub pitch_d_m: Option<f64>,
    pub throat_r_m: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RollingKind {
    Ball,
    AngularBall,
    Taper,
    Cylinder,
    Seal,
}

impl RollingKind {
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        let lower = name.trim().to_ascii_lowercase();
        match lower.as_str() {
            "ball" => Some(Self::Ball),
            "angular_ball" | "angularball" | "angular-ball" => Some(Self::AngularBall),
            "taper" | "tapered" => Some(Self::Taper),
            "cylinder" | "cylindrical" | "roller" => Some(Self::Cylinder),
            "seal" => Some(Self::Seal),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ball => "ball",
            Self::AngularBall => "angular_ball",
            Self::Taper => "taper",
            Self::Cylinder => "cylinder",
            Self::Seal => "seal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RollingHint {
    pub kind: RollingKind,
    pub slope_rad: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnurlHint {
    Straight,
    Diamond,
}

impl KnurlHint {
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        let lower = name.trim().to_ascii_lowercase();
        match lower.as_str() {
            "straight" => Some(Self::Straight),
            "diamond" => Some(Self::Diamond),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Straight => "straight",
            Self::Diamond => "diamond",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BreakoutModeHint {
    #[default]
    Local,
    Slice,
    Exclude,
    Half,
    Full,
}

impl BreakoutModeHint {
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        let lower = name.trim().to_ascii_lowercase();
        match lower.as_str() {
            "local" | "breakout" => Some(Self::Local),
            "slice" | "section" => Some(Self::Slice),
            "exclude" | "omit" => Some(Self::Exclude),
            "half" => Some(Self::Half),
            "full" => Some(Self::Full),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Slice => "slice",
            Self::Exclude => "exclude",
            Self::Half => "half",
            Self::Full => "full",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BreakoutHint {
    pub of: Option<String>,
    pub view: Option<String>,
    pub polygon_2d_m: Vec<[f64; 2]>,
    pub slice: Option<f64>,
    pub exclude: Vec<String>,
    pub mode: BreakoutModeHint,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FluidMediumHint {
    pub kind: String,
    pub low_m: Option<f64>,
    pub high_m: Option<f64>,
    pub views: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetSpecHint {
    pub size: String,
    pub scale_num: u32,
    pub scale_den: u32,
    pub standard: String,
    pub language: String,
    pub decimal_comma: bool,
    pub views: Vec<String>,
}

impl Default for SheetSpecHint {
    fn default() -> Self {
        Self {
            size: "A3".to_owned(),
            scale_num: 1,
            scale_den: 1,
            standard: "ISO".to_owned(),
            language: "en".to_owned(),
            decimal_comma: false,
            views: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DraftingHints {
    pub whole: bool,
    pub kind: DraftPartKind,
    pub hatch: Option<bool>,
    pub hex: Option<HexHint>,
    pub thread: Option<ThreadHint>,
    pub helix: Option<HelixHint>,
    pub rolling: Option<RollingHint>,
    pub split_washer: bool,
    pub knurl: Option<KnurlHint>,
    pub circles_m: Vec<f64>,
    pub breakouts: Vec<BreakoutHint>,
    pub media: Vec<FluidMediumHint>,
    pub sheet: Option<SheetSpecHint>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DraftedBodyHints {
    pub path: String,
    pub part_name: String,
    pub hints: DraftingHints,
}

#[must_use]
pub fn extract_drafting_hints(record: &BTreeMap<String, Value>) -> DraftingHints {
    let Some(Value::PartInstance(cad)) = record.get("cad") else {
        return DraftingHints::default();
    };
    parse_cad_fields(&cad.fields)
}

#[must_use]
pub fn lower_drafting_scene(root: &EvaluatedPart) -> Vec<DraftedBodyHints> {
    let mut out = Vec::new();
    collect_drafted_bodies(root, false, true, &mut out);
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn collect_drafted_bodies(
    part: &EvaluatedPart,
    inherited_whole: bool,
    is_root: bool,
    out: &mut Vec<DraftedBodyHints>,
) {
    let mut hints = extract_drafting_hints(&part.fields);
    let effective_whole = inherited_whole || hints.whole;
    hints.whole = effective_whole;
    if !is_root {
        hints.sheet = None;
    }

    out.push(DraftedBodyHints {
        path: part.path.clone(),
        part_name: part.part_name.clone(),
        hints,
    });

    for (key, child) in &part.children {
        if is_metadata_child(key, &child.part_name) {
            continue;
        }
        collect_drafted_bodies(child, effective_whole, false, out);
    }
}

fn is_metadata_child(key: &str, part_name: &str) -> bool {
    let lower_key = key.to_ascii_lowercase();
    let lower_name = part_name.to_ascii_lowercase();
    if lower_key == "cad" || lower_name == "cad" {
        return true;
    }
    matches!(
        lower_name.as_str(),
        "material"
            | "finish"
            | "pose"
            | "motion"
            | "sheet"
            | "breakout"
            | "medium"
            | "thread"
            | "helix"
            | "rolling"
    )
}
