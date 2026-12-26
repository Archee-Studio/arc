mod check;
mod domain;
mod env;
mod hatch;
mod infer;
mod ref_id;
mod registry;
mod schema;
mod thread;

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use arc_design::{Design, Fact, Library, Node, Value, design};

pub use arc_design::{FitError, FitKind, FitZone, ResolvedFit, TypedFit, ZoneDeviationUm};
pub use check::{validate_all_profiles, validate_profile, validate_raw_profile};
pub use domain::{DomainProfile, ProfileMode, StandardDomain};
pub use env::{
    Compatibility, CompatibilityIssue, CompatibilityKind, StandardEnv, check_compatibility,
    infer_env, infer_env_for_profile,
};
pub use hatch::{HatchClass, hatch_pattern_for};
pub use infer::{
    AdoptionRelation, ChainError, Evidence, GridKind, InferTier, PaperKind, Projection,
    ResolvedStandard, StandardId, StandardProvenance, StandardSignals, UnitSystem, infer,
    resolve_chain_from,
};
pub use ref_id::{StandardRef, StandardRefParseError, StandardStatus};
pub use registry::{
    EquivalenceEdge, EquivalenceRelation, RefCheck, RefIssueKind, Resolution, StandardEntry,
    StandardRegistry, TranslatedRef,
};
pub use schema::{
    DecimalSep, GeneralTol, OilLevelStyle, ProfileId, SchemaError, StandardParseError,
    StandardProfile, ToothMark, TorqueUnit, TypedLayerPen, suggest_profile, suggest_standard,
};
pub use thread::{ThreadError, TypedThread};

use crate::figure::{Figure, decimals};
use crate::flat::Ink;
use crate::paper::{Item, Words};
use crate::tongue::Tongue;
use crate::wrap::{merge_sheet_cad, sheet_hint};

const FILES: [(&str, &str); 12] = [
    ("ISO", include_str!("../data/standard/iso.arcl")),
    ("DIN", include_str!("../data/standard/din.arcl")),
    ("TCVN", include_str!("../data/standard/tcvn.arcl")),
    ("GOST", include_str!("../data/standard/gost.arcl")),
    ("ASME", include_str!("../data/standard/asme.arcl")),
    ("JIS", include_str!("../data/standard/jis.arcl")),
    ("GB", include_str!("../data/standard/gb.arcl")),
    ("BS", include_str!("../data/standard/bs.arcl")),
    ("KS", include_str!("../data/standard/ks.arcl")),
    ("IS", include_str!("../data/standard/is.arcl")),
    ("NF", include_str!("../data/standard/nf.arcl")),
    ("ANSI", include_str!("../data/standard/ansi.arcl")),
];
pub const STANDARDS: [&str; 11] = [
    "ISO", "DIN", "TCVN", "GOST", "ASME", "JIS", "GB", "BS", "KS", "IS", "NF",
];
const FIRST: &str = "ISO";
const PLAIN: &str = "Continuous";
const TCVN_LEGACY_SRC: &str = include_str!("../data/standard/tcvn_legacy.arcl");

pub fn legacy_tcvn_raw() -> Option<Value> {
    let library = Library::load("TCVN_LEGACY", &|_| Some(TCVN_LEGACY_SRC.to_owned())).ok()?;
    let (found, _) = design(&library, None).ok()?;
    found.root.fact("cad").cloned()
}

pub fn validate_tcvn_legacy_profile() -> Result<Value, SchemaError> {
    let raw =
        legacy_tcvn_raw().ok_or_else(|| SchemaError::UnknownProfile("TCVN_LEGACY".to_owned()))?;
    validate_raw_profile("TCVN_LEGACY", &raw)?;
    let none = Value::Record(Vec::new());
    let base = READY.get(FIRST).unwrap_or(&none);
    let mut merged = laid(base, &raw);
    if let Value::Record(fields) = &mut merged {
        fields.retain(|(key, _)| !matches!(key.as_str(), "extends" | "adoption"));
    }
    Ok(merged)
}

static READY: LazyLock<BTreeMap<&str, Value>> = LazyLock::new(|| {
    let read = |(name, text): (&'static str, &str)| {
        let library = Library::load(name, &|_| Some(text.to_owned())).ok()?;
        let (found, _) = design(&library, None).ok()?;
        Some((name, found.root.fact("cad")?.clone()))
    };
    FILES.into_iter().filter_map(read).collect()
});

static USUAL: LazyLock<Look> = LazyLock::new(|| {
    let first = READY.get(FIRST);
    Look::of(first.unwrap_or(&Value::Record(Vec::new())), &mut Vec::new())
});

fn laid(under: &Value, over: &Value) -> Value {
    let listed;
    let (low, top) = match (under, over) {
        (Value::Record(low), Value::Record(top)) => (low, top),
        (Value::Record(low), Value::List(_)) => {
            listed = vec![("rows".to_owned(), over.clone())];
            (low, &listed)
        }
        _ => return over.clone(),
    };
    let mut out = low.clone();
    for (name, value) in top {
        if let Some((_, known)) = out.iter_mut().find(|(known, _)| known == name) {
            *known = laid(known, value);
        } else {
            out.push((name.clone(), value.clone()));
        }
    }
    Value::Record(out)
}

fn lookup_key(name: &str) -> Option<&'static str> {
    let trimmed = name.trim();
    let exact = FILES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(trimmed))
        .map(|(known, _)| *known);
    if exact.is_some() {
        return exact;
    }
    StandardId::parse(trimmed).and_then(profile_key)
}

fn profile_key(id: StandardId) -> Option<&'static str> {
    let code = id.code();
    let direct = FILES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(code))
        .map(|(known, _)| *known);
    if direct.is_some() {
        return direct;
    }
    match id {
        StandardId::Asme => FILES
            .iter()
            .find(|(known, _)| *known == "ANSI")
            .map(|(known, _)| *known),
        _ => None,
    }
}

fn declared_base(name: &'static str) -> Option<&'static str> {
    let cad = READY.get(name)?;
    if let Some(extends) = cad.field("extends").and_then(Value::text) {
        return Some(extends);
    }
    (name != FIRST).then_some(FIRST)
}

pub fn registered_profiles() -> Vec<&'static str> {
    FILES.into_iter().map(|(name, _)| name).collect()
}

pub fn resolve_chain(name: &str) -> Result<Vec<&'static str>, ChainError> {
    resolve_chain_from(name, lookup_key, declared_base)
}

pub fn resolve_profile(name: &str) -> Result<Value, ChainError> {
    let chain = resolve_chain(name)?;
    let none = Value::Record(Vec::new());
    let mut all = READY.get(FIRST).unwrap_or(&none).clone();
    if let Some((first, rest)) = chain.split_first() {
        all = READY.get(first).unwrap_or(&none).clone();
        for key in rest {
            if let Some(delta) = READY.get(key) {
                all = laid(&all, delta);
            }
        }
    }
    Ok(all)
}

#[must_use]
pub(crate) fn signals_from(root: &Node) -> StandardSignals {
    let given = sheet_hint(root, "standard");
    let explicit = given
        .and_then(|value| value.text().or_else(|| value.field("of")?.text()))
        .and_then(StandardId::parse);
    let paper = sheet_hint(root, "sheet")
        .and_then(Value::text)
        .and_then(PaperKind::from_sheet);
    let projection = sheet_hint(root, "projection")
        .and_then(Value::text)
        .and_then(Projection::parse);
    StandardSignals {
        explicit,
        paper,
        projection,
        ..StandardSignals::default()
    }
}

#[must_use]
pub fn resolve(root: &Node) -> StandardProvenance {
    let resolved = infer(&signals_from(root));
    let chain = profile_key(resolved.id)
        .and_then(|key| resolve_chain(key).ok())
        .map(|keys| {
            keys.into_iter()
                .filter_map(StandardId::parse)
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|| {
            if resolved.id == StandardId::Iso {
                vec![StandardId::Iso]
            } else {
                vec![StandardId::Iso, resolved.id]
            }
        });
    resolved.with_base_chain(chain)
}

fn named(root: &Node, given: Option<&Value>, wrong: &mut Vec<String>) -> &'static str {
    let mut fallback_signals = signals_from(root);
    fallback_signals.explicit = None;
    let usual = profile_key(infer(&fallback_signals).id).unwrap_or(FIRST);
    let asked = given.and_then(|value| value.text().or_else(|| value.field("of")?.text()));
    let Some(asked) = asked else {
        if matches!(given, Some(value) if !matches!(value, Value::Record(_))) {
            wrong.push(format!("`{}.cad.standard` {}", root.path, wanted()));
        }
        return usual;
    };
    lookup_key(asked).unwrap_or_else(|| {
        let hint = suggest_profile(asked)
            .map(|best| format!("; did you mean \"{best}\"?"))
            .unwrap_or_default();
        wrong.push(format!(
            "there is no standard `{asked}`{hint}, so {usual} was used; it {}",
            wanted()
        ));
        usual
    })
}

fn wanted() -> String {
    let names = FILES.map(|(name, _)| format!("\"{name}\"")).join(", ");
    format!(
        "is one of {names}, a drawing to follow such as \"uploads/ours.dwg\", or a record such as {{ of = \"TCVN\", style = {{ text = 2.5 mm }} }}"
    )
}

fn settled(root: &Node, wrong: &mut Vec<String>) -> Value {
    let inherited = merge_sheet_cad(root);
    let effective = inherited.as_ref().or_else(|| root.fact("cad"));
    let given = effective.and_then(|cad| cad.field("standard"));
    let name = named(root, given, wrong);
    let none = Value::Record(Vec::new());
    let mut all =
        resolve_profile(name).unwrap_or_else(|_| READY.get(FIRST).unwrap_or(&none).clone());
    if let Value::Record(fields) = &mut all {
        fields.retain(|(key, _)| !matches!(key.as_str(), "extends" | "adoption"));
    }
    if let Some(Value::Record(fields)) = given {
        let own = fields.iter().filter(|(name, _)| name != "of");
        all = laid(&all, &Value::Record(own.cloned().collect()));
    }
    if let Some(own @ Value::Record(_)) = effective {
        all = laid(&all, own);
    }
    let told = |cad: Option<&Value>| {
        let style = cad.and_then(|cad| cad.field("style"));
        style.is_some_and(|style| style.field("comma").is_some())
    };
    let own = READY.get(name).filter(|_| name != FIRST);
    let tongue = Tongue::of(root);
    if tongue.foreign() && !told(own) && !told(given) && !told(effective) {
        let comma = vec![("comma".to_owned(), Value::Flag(true))];
        let style = ("style".to_owned(), Value::Record(comma));
        all = laid(&all, &Value::Record(vec![style]));
    }
    all
}

pub(crate) fn default_of<'a>(root: &'a Node, key: &str) -> Option<&'a str> {
    sheet_hint(root, "defaults")?.field(key)?.text()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub projection: Projection,
    pub comma: bool,
    pub margins: Margins,
    pub general: String,
    pub basic_rack: String,
    pub numbers: String,
}

#[must_use]
pub fn profile(name: &str) -> Option<Profile> {
    let key = FILES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(name.trim()))?
        .0;
    let cad = resolve_profile(key).ok()?;
    let projection = match cad.field("projection").and_then(Value::text) {
        Some("third") => Projection::Third,
        _ => Projection::First,
    };
    let comma = cad
        .field("style")
        .and_then(|style| style.field("comma"))
        .and_then(Value::flag)
        == Some(true);
    let defaults = cad.field("defaults");
    let pick = |field: &str| {
        defaults
            .and_then(|rec| rec.field(field))
            .and_then(Value::text)
            .unwrap_or("")
            .to_owned()
    };
    Some(Profile {
        name: key.to_owned(),
        projection,
        comma,
        margins: Margins::of(&cad),
        general: pick("general"),
        basic_rack: pick("basic_rack"),
        numbers: cad
            .field("numbers")
            .and_then(Value::text)
            .unwrap_or("shelf")
            .to_owned(),
    })
}

pub(crate) fn ruled(design: &Design, wrong: &mut Vec<String>) -> Design {
    let all = settled(&design.root, wrong);
    let tongue = Tongue::of(&design.root);
    let mut out = design.clone();
    match out.root.facts.iter_mut().find(|fact| fact.name == "cad") {
        Some(fact) => fact.value = all,
        None => out.root.facts.push(Fact {
            name: "cad".to_owned(),
            value: all,
            formula: String::new(),
            input: false,
            hidden: true,
            file: String::new(),
            line: 0,
            spot: None,
            origin: None,
            rests: Vec::new(),
        }),
    }
    Figure::of(&out.root).write(&mut out.root);
    tongue.marks(&mut out.root);
    out
}

pub(crate) fn shows(value: &Value, name: &str) -> bool {
    match value {
        Value::Text(text) => text == name,
        Value::List(items) => items.iter().any(|item| shows(item, name)),
        Value::Record(fields) => fields.iter().any(|(_, value)| shows(value, name)),
        _ => false,
    }
}

#[must_use]
pub fn place(design: &Design, name: &str) -> bool {
    let cad = settled(&design.root, &mut Vec::new());
    cad.field("corner")
        .map_or_else(|| BLOCK.contains(&name), |corner| shows(corner, name))
}

pub(crate) const BLOCK: [&str; 2] = ["note", "mass"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pen {
    pub name: String,
    pub color: i16,
    pub width: f64,
    pub line: String,
    pub dash: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Margins {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Margins {
    pub const USUAL: Self = Self {
        left: 10.0,
        top: 10.0,
        right: 10.0,
        bottom: 10.0,
    };

    #[must_use]
    pub fn read(root: &Node) -> Self {
        let none = Value::Record(Vec::new());
        Self::of(root.fact("cad").unwrap_or(&none))
    }

    fn of(cad: &Value) -> Self {
        let Some(given) = cad.field("margins") else {
            return Self::USUAL;
        };
        let side = |name: &str, fallback: f64| {
            given
                .field(name)
                .and_then(Value::number)
                .map(|q| q.base)
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(fallback)
        };
        Self {
            left: side("left", Self::USUAL.left),
            top: side("top", Self::USUAL.top),
            right: side("right", Self::USUAL.right),
            bottom: side("bottom", Self::USUAL.bottom),
        }
    }
}

fn default_margins() -> Margins {
    Margins::USUAL
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pens: Vec<(Ink, Pen)>,
    spare: Pen,
    pub font: String,
    pub comma: bool,
    #[serde(default = "default_margins")]
    pub margins: Margins,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projection: Option<Projection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    shade_tints: Vec<[f32; 3]>,
}

const PENS: [(Ink, &str); 10] = [
    (Ink::Outline, "outline"),
    (Ink::Hidden, "hidden"),
    (Ink::Center, "center"),
    (Ink::Dim, "dim"),
    (Ink::Hatch, "hatch"),
    (Ink::Text, "text"),
    (Ink::Frame, "frame"),
    (Ink::Thin, "thin"),
    (Ink::Cut, "cut"),
    (Ink::Phantom, "phantom"),
];

const KEYS: [&str; 6] = ["name", "dxf_name", "color", "width", "line", "dash"];

fn whole(value: &Value) -> Option<i16> {
    let base = value.number()?.base;
    (1..=255).find(|one| (f64::from(*one) - base).abs() < 1e-9)
}

fn pen(ink: Ink, given: Option<&Value>) -> Pen {
    let field = |name: &str| given.and_then(|value| value.field(name));
    let text = |name: &str, usual: &str| {
        let found = field(name).and_then(Value::text);
        found.unwrap_or(usual).to_owned()
    };
    let dash = match field("dash") {
        Some(Value::List(parts)) => parts
            .iter()
            .filter_map(Value::number)
            .map(|part| part.base)
            .filter(|part| *part > 0.0)
            .collect(),
        _ => Vec::new(),
    };
    let width = field("width").and_then(Value::number).map(|q| q.base);
    Pen {
        name: field("dxf_name")
            .or_else(|| field("name"))
            .and_then(Value::text)
            .unwrap_or(ink.layer())
            .to_owned(),
        color: field("color").and_then(whole).unwrap_or(7),
        width: width.filter(|width| *width > 0.0).unwrap_or(0.25),
        line: text("line", PLAIN),
        dash,
    }
}

impl Look {
    pub(crate) fn read(root: &Node, wrong: &mut Vec<String>) -> Self {
        let none = Value::Record(Vec::new());
        Self::of(root.fact("cad").unwrap_or(&none), wrong)
    }

    fn of(cad: &Value, wrong: &mut Vec<String>) -> Self {
        let layers = cad.field("layers");
        if let Some(Value::Record(fields)) = layers {
            for (name, given) in fields {
                if !PENS.iter().any(|(_, known)| known == name) {
                    let known = PENS.map(|(_, known)| known).join(", ");
                    wrong.push(format!(
                        "`cad.layers.{name}` was ignored; a sheet has {known}"
                    ));
                }
                let Value::Record(own) = given else {
                    continue;
                };
                for (key, _) in own.iter().filter(|(key, _)| !KEYS.contains(&key.as_str())) {
                    let known = KEYS.join(", ");
                    wrong.push(format!(
                        "`cad.layers.{name}.{key}` was ignored; a layer has {known}"
                    ));
                }
            }
        }
        let given = |name: &str| layers.and_then(|value| value.field(name));
        let font = cad.field("font").and_then(Value::text);
        let comma = cad.field("style").and_then(|style| style.field("comma"));
        let projection = match cad.field("projection").and_then(Value::text) {
            Some(text) => Projection::parse(text),
            None => Some(Projection::First),
        };
        Self {
            pens: PENS
                .into_iter()
                .map(|(ink, name)| (ink, pen(ink, given(name))))
                .collect(),
            spare: pen(Ink::Thin, None),
            font: font.unwrap_or("arial.ttf").to_owned(),
            comma: comma.and_then(Value::flag) == Some(true),
            margins: Margins::of(cad),
            projection,
            shade_tints: Vec::new(),
        }
    }

    #[must_use]
    pub fn shade_tint(&self, index: usize) -> Option<[f32; 3]> {
        self.shade_tints.get(index).copied()
    }

    #[must_use]
    pub fn shade_tints(&self) -> &[[f32; 3]] {
        &self.shade_tints
    }

    pub fn set_shade_tints(&mut self, tints: Vec<[f32; 3]>) {
        self.shade_tints = tints;
    }

    #[must_use]
    pub fn usual() -> Self {
        USUAL.clone()
    }

    #[must_use]
    pub fn pen(&self, ink: Ink) -> &Pen {
        let found = self.pens.iter().find(|(known, _)| *known == ink);
        found.map_or(&self.spare, |(_, pen)| pen)
    }

    pub(crate) fn tighten_dense(&mut self) {
        let step = |w: f64| match w {
            w if (0.65..=0.75).contains(&w) => 0.5,
            w if (0.55..0.65).contains(&w) => 0.4,
            w if (0.45..0.55).contains(&w) => 0.35,
            w if (0.28..0.35).contains(&w) => 0.2,
            w if (0.22..0.28).contains(&w) => 0.18,
            _ => w,
        };
        for (_, pen) in &mut self.pens {
            pen.width = step(pen.width);
        }
        self.spare.width = step(self.spare.width);
    }
}

fn worded(words: &mut Words) {
    words.text = decimals((&words.text, words.ink == Ink::Dim));
}

pub(crate) fn commas(items: &mut [Item]) {
    for item in items {
        match item {
            Item::Sign(sign) => {
                commas(&mut sign.parts);
                sign.tags.iter_mut().for_each(|tag| worded(&mut tag.words));
                for slot in sign.grid.iter_mut().flat_map(|grid| &mut grid.slots) {
                    slot.text = decimals((&slot.text, false));
                }
            }
            Item::Dim(dim) => dim.label = decimals((&dim.label, true)),
            Item::Angle(angle) => angle.label = decimals((&angle.label, true)),
            Item::Radius(radius) => radius.label = decimals((&radius.label, true)),
            Item::Words(words) => worded(words),
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "standard.test.rs"]
mod tests;
