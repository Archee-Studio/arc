use arc_kernel::solid::V3;
use arc_machine::{Node, Value};

pub(crate) use crate::ink::flat::{Ink, P2};
use crate::layout::rules::standard::Look;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
    Above,
    Below,
}

impl Side {
    pub(crate) const fn upright(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    pub(crate) const fn far(self) -> bool {
        matches!(self, Self::Right | Self::Above)
    }

    pub(crate) const fn way(self) -> P2 {
        match self {
            Self::Left => P2::new(-1.0, 0.0),
            Self::Right => P2::new(1.0, 0.0),
            Self::Above => P2::new(0.0, 1.0),
            Self::Below => P2::new(0.0, -1.0),
        }
    }

    pub(crate) fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            "above" | "top" => Ok(Self::Above),
            "below" | "bottom" => Ok(Self::Below),
            other => Err(format!(
                "side is \"left\", \"right\", \"above\", \"below\", \"top\" or \"bottom\", not `{other}`"
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewRole {
    First,
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Steer {
    pub(crate) view: Option<String>,
    pub(crate) side: Option<Side>,
    pub(crate) layer: Option<String>,
}

impl Steer {
    pub(crate) fn read(value: &Value) -> Result<Self, String> {
        let view = match value.field("view") {
            None => None,
            Some(Value::Text(text)) => {
                let trimmed = text.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            }
            Some(_) => return Err("view is a view name as text".to_owned()),
        };
        let side = match value.field("side") {
            None => None,
            Some(Value::Text(text)) => Some(Side::parse(text)?),
            Some(_) => return Err("side is \"left\", \"right\", \"above\" or \"below\"".to_owned()),
        };
        let layer = match value.field("layer") {
            None => None,
            Some(Value::Text(text)) => {
                let trimmed = text.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            }
            Some(_) => return Err("layer is a layer name as text".to_owned()),
        };
        Ok(Self { view, side, layer })
    }

    pub(crate) fn matches_view(&self, name: &str, role: ViewRole) -> bool {
        self.view
            .as_deref()
            .map_or(role == ViewRole::First, |wanted| wanted == name)
    }

    pub(crate) fn layer_for<'a>(&'a self, look: &'a Look, ink: Ink) -> &'a str {
        self.layer
            .as_deref()
            .unwrap_or_else(|| look.pen(ink).name.as_str())
    }
}

const GEOM_KEYS: [&str; 9] = [
    "length", "ordinate", "radius", "diameter", "pitch", "angle", "arc", "leader", "hide",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DimRule {
    pub(crate) steer: Steer,
    pub(crate) label: Option<String>,
    pub(crate) kind: Option<String>,
    pub(crate) limits: Option<String>,
}

fn norm_label(text: &str) -> String {
    text.trim()
        .replace(',', ".")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn asked(root: &Node, mut spans: Vec<(V3, V3)>) -> Vec<(V3, V3)> {
    let items = match root.hint("cad", "dims") {
        Some(Value::List(items)) => items.as_slice(),
        _ => &[],
    };
    let rules: Vec<DimRule> = items
        .iter()
        .filter_map(|value| DimRule::read(value).ok().flatten())
        .collect();
    spans.retain(|(a, b)| {
        let label = format!("{:.0}", (*b - *a).size());
        rules.iter().any(|rule| rule.names(&label))
    });
    spans
}

fn label_matches(actual: &str, wanted: &str) -> bool {
    let actual = norm_label(actual);
    let wanted = norm_label(wanted);
    if wanted.is_empty() {
        return false;
    }
    if actual == wanted {
        return true;
    }
    actual.strip_prefix(&wanted).is_some_and(|rest| {
        rest.is_empty() || rest.starts_with([' ', '\u{b1}', '+', '-', crate::ink::paper::STACK])
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpanAxis {
    Horizontal,
    Vertical,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CutKind {
    Cut,
    Solid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpanRole {
    Centres,
    Feet,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpanFact {
    pub(crate) cut: CutKind,
    pub(crate) axis: SpanAxis,
    pub(crate) role: SpanRole,
}

impl DimRule {
    pub(crate) fn read(value: &Value) -> Result<Option<Self>, String> {
        let Value::Record(fields) = value else {
            return Ok(None);
        };
        if fields
            .iter()
            .any(|(name, _)| GEOM_KEYS.contains(&name.as_str()))
        {
            return Ok(None);
        }
        let has_label = value.field("label").is_some();
        let has_kind = value.field("kind").is_some();
        if !has_label && !has_kind {
            return Ok(None);
        }
        let steer = Steer::read(value)?;
        let label = match value.field("label") {
            None => None,
            Some(Value::Text(text)) => {
                let trimmed = text.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            }
            Some(_) => return Err("label is text".to_owned()),
        };
        let kind = match value.field("kind") {
            None => None,
            Some(Value::Text(text)) => {
                let trimmed = text.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            }
            Some(_) => return Err("kind is text".to_owned()),
        };
        let limits = match value.field("tolerance") {
            None => None,
            Some(Value::List(list)) if list.is_empty() => None,
            Some(given) => Some(
                crate::layout::marks::bound(given)
                    .ok_or("tolerance is 0.1 mm or [0.2 mm, -0.1 mm]")?,
            ),
        };
        Ok(Some(Self {
            steer,
            label,
            kind,
            limits,
        }))
    }

    pub(crate) fn matches_view(&self, name: &str) -> bool {
        self.steer
            .view
            .as_deref()
            .is_none_or(|wanted| wanted == name)
    }

    pub(crate) fn names(&self, wanted: &str) -> bool {
        let label = self.label.as_deref();
        self.kind.is_none() && label.is_some_and(|label| label_matches(wanted, label))
    }

    pub(crate) fn matches_span(&self, label: &str, fact: SpanFact) -> bool {
        if self.label.is_none() && self.kind.is_none() {
            return false;
        }
        let cut = fact.cut == CutKind::Cut;
        let kind_ok = self.kind.as_deref().is_none_or(|kind| match kind {
            "slot_width" => cut && fact.axis == SpanAxis::Horizontal,
            "slot_depth" => cut && fact.axis == SpanAxis::Vertical,
            "cut" => cut,
            "span" => true,
            "centres" => fact.role == SpanRole::Centres,
            "feet" => fact.role == SpanRole::Feet,
            _ => false,
        });
        let label_ok = self
            .label
            .as_deref()
            .is_none_or(|wanted| label_matches(label, wanted));
        kind_ok && label_ok
    }
}
