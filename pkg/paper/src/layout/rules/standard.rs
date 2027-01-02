mod infer;
mod layer;
mod schema;
mod tables;

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use arc_machine::{Design, Fact, Node, Value};

pub(crate) use crate::layout::rules::standard::infer::{
    ChainError, PaperKind, Projection, StandardId, StandardProvenance, StandardSignals, UnitSystem,
    infer, resolve_chain_from,
};
pub(crate) use crate::layout::rules::standard::layer::told;
use crate::layout::rules::standard::schema::{STANDARDS, lookup_spec, suggest};

pub(crate) use crate::ink::figure::{Figure, decimals};
pub(crate) use crate::ink::flat::Ink;
pub(crate) use crate::ink::paper::{Item, Words};
use crate::layout::rules::tongue::Tongue;
use crate::layout::rules::wrap::{merge_sheet_cad, sheet_hint};

const FIRST: &str = "ISO";
const PLAIN: &str = "Continuous";

static READY: LazyLock<BTreeMap<&'static str, Value>> = LazyLock::new(|| {
    let mut all = tables::tables();
    for (code, drafted) in &*layer::KNOWN {
        if let Some(own) = all.get_mut(code.as_str()) {
            *own = laid(own, drafted);
        }
    }
    all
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

pub(crate) fn lookup_key(name: &str) -> Option<&'static str> {
    lookup_spec(name).map(|spec| spec.name)
}

fn declared_base(name: &'static str) -> Option<&'static str> {
    let cad = READY.get(name)?;
    if let Some(extends) = cad.field("extends").and_then(Value::text) {
        return Some(extends);
    }
    (name != FIRST).then_some(FIRST)
}

pub(crate) fn resolve_chain(name: &str) -> Result<Vec<&'static str>, ChainError> {
    resolve_chain_from(name, lookup_key, declared_base)
}

pub(crate) fn resolve_profile(name: &str) -> Result<Value, ChainError> {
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
pub(crate) fn resolve(root: &Node) -> StandardProvenance {
    let resolved = infer(&signals_from(root));
    let chain = resolve_chain(resolved.id.code())
        .ok()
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
    let usual = infer(&fallback_signals).id.code();
    let asked = given.and_then(|value| value.text().or_else(|| value.field("of")?.text()));
    let Some(asked) = asked else {
        if matches!(given, Some(value) if !matches!(value, Value::Record(_))) {
            wrong.push(format!("`{}.cad.standard` {}", root.path, wanted()));
        }
        return usual;
    };
    lookup_key(asked).unwrap_or_else(|| {
        let hint = suggest(asked)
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
    let names = STANDARDS.map(|spec| format!("\"{}\"", spec.name)).join(", ");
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
    if let Some(Value::Record(fields)) = effective {
        let filtered: Vec<_> = fields
            .iter()
            .filter(|(k, v)| !(k == "numbers" && v.text() == Some("")))
            .cloned()
            .collect();
        all = laid(&all, &Value::Record(filtered));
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

pub(crate) fn ruled(design: &Design, wrong: &mut Vec<String>) -> Design {
    let all = settled(&design.root, wrong);
    let tongue = Tongue::of(&design.root);
    let mut out = design.clone();
    match out.root.facts.iter_mut().find(|fact| fact.name == "cad") {
        Some(fact) => fact.value = all,
        None => out.root.facts.push(Fact::new("cad".to_owned(), all, false, true)),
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
pub(crate) fn place(design: &Design, name: &str) -> bool {
    let cad = settled(&design.root, &mut Vec::new());
    cad.field("corner")
        .map_or_else(|| BLOCK.contains(&name), |corner| shows(corner, name))
}

pub(crate) const BLOCK: [&str; 2] = ["note", "mass"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Pen {
    pub(crate) name: String,
    pub(crate) color: i16,
    pub(crate) width: f64,
    pub(crate) line: String,
    pub(crate) dash: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Margins {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) right: f64,
    pub(crate) bottom: f64,
}

impl Margins {
    pub(crate) const USUAL: Self = Self {
        left: 10.0,
        top: 10.0,
        right: 10.0,
        bottom: 10.0,
    };

    #[must_use]
    pub(crate) fn read(root: &Node) -> Self {
        let none = Value::Record(Vec::new());
        Self::of(root.fact("cad").unwrap_or(&none), &mut Vec::new())
    }

    fn of(cad: &Value, wrong: &mut Vec<String>) -> Self {
        let Some(given) = cad.field("margins") else {
            return Self::USUAL;
        };
        if let Value::Record(fields) = given {
            const MARGIN_KEYS: [&str; 4] = ["left", "top", "right", "bottom"];
            for (name, _) in fields.iter().filter(|(k, _)| !MARGIN_KEYS.contains(&k.as_str())) {
                let hint = MARGIN_KEYS
                    .iter()
                    .map(|k| (arc_machine::damerau_levenshtein(name, k), *k))
                    .filter(|(d, _)| *d <= 2)
                    .min_by_key(|(d, _)| *d)
                    .map(|(_, k)| format!("; did you mean `{k}`?"))
                    .unwrap_or_default();
                wrong.push(format!(
                    "`cad.margins.{name}` was ignored{hint}; margins take left, top, right, bottom"
                ));
            }
        }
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
pub(crate) struct Look {
    pens: Vec<(Ink, Pen)>,
    spare: Pen,
    pub(crate) font: String,
    #[serde(default)]
    pub(crate) lean: f64,
    pub(crate) comma: bool,
    #[serde(default = "default_margins")]
    pub(crate) margins: Margins,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) projection: Option<Projection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    shade_tints: Vec<[f32; 3]>,
}

const PENS: [(Ink, &str); 8] = [
    (Ink::Outline, "outline"),
    (Ink::Hidden, "hidden"),
    (Ink::Center, "center"),
    (Ink::Dim, "dim"),
    (Ink::Hatch, "hatch"),
    (Ink::Text, "text"),
    (Ink::Frame, "frame"),
    (Ink::Thin, "thin"),
];

const LEAN: f64 = std::f64::consts::PI / 12.0;
const KEYS: [&str; 5] = ["name", "color", "width", "line", "dash"];

fn whole(value: &Value) -> Option<i16> {
    let base = value.number()?.base;
    (1..=255).find(|one| (f64::from(*one) - base).abs() < 1e-9)
}

fn pen(ink: Ink, given: Option<&Value>) -> Pen {
    let field = |name: &str| given.and_then(|value| value.field(name));
    let text = |name: &str, usual: &str| {
        let found = field(name).and_then(Value::text).unwrap_or(usual);
        found.chars().filter(|c| !c.is_control()).collect::<String>()
    };
    let dash = match field("dash") {
        Some(Value::List(parts)) => parts
            .iter()
            .filter_map(Value::number)
            .map(|part| part.base)
            .filter(|part| part.is_finite() && *part > 0.0)
            .collect(),
        _ => Vec::new(),
    };
    let width = field("width").and_then(Value::number).map(|q| q.base);
    Pen {
        name: text("name", ink.layer()),
        color: field("color").and_then(whole).unwrap_or(7),
        width: width
            .filter(|width| width.is_finite() && *width > 0.0)
            .unwrap_or(0.25),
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
        let lean = cad.field("lean").and_then(Value::number).map(|q| q.base);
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
            font: font.unwrap_or("isocpeur.ttf").to_owned(),
            lean: lean.filter(|lean| lean.abs() < 1.0).unwrap_or(LEAN),
            comma: comma.and_then(Value::flag) == Some(true),
            margins: Margins::of(cad, wrong),
            projection,
            shade_tints: Vec::new(),
        }
    }

    #[must_use]
    pub(crate) fn shade_tint(&self, index: usize) -> Option<[f32; 3]> {
        self.shade_tints.get(index).copied()
    }

    #[must_use]
    pub(crate) fn shade_tints(&self) -> &[[f32; 3]] {
        &self.shade_tints
    }

    pub(crate) fn set_shade_tints(&mut self, tints: Vec<[f32; 3]>) {
        self.shade_tints = tints;
    }

    #[must_use]
    pub(crate) fn usual() -> Self {
        USUAL.clone()
    }

    #[must_use]
    pub(crate) fn pen(&self, ink: Ink) -> &Pen {
        let found = self.pens.iter().find(|(known, _)| *known == ink);
        found.map_or(&self.spare, |(_, pen)| pen)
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
mod tests {
    use super::*;

    #[test]
    fn misspelled_margin_key_is_reported() {
        let margins = Value::Record(vec![("lfet".to_owned(), Value::Flag(true))]);
        let cad = Value::Record(vec![("margins".to_owned(), margins)]);
        let mut wrong = Vec::new();
        let _ = Margins::of(&cad, &mut wrong);
        assert!(
            wrong.iter().any(|m| m.contains("cad.margins.lfet") && m.contains("did you mean `left`")),
            "{wrong:?}"
        );
    }
}
