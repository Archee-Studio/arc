use std::sync::LazyLock;

use arc_design::{Design, Node, Value};

pub(super) struct FitRule {
    pub(super) feature: &'static str,
    pub(super) kind_terms: Vec<&'static str>,
    pub(super) name_terms: Vec<&'static str>,
    pub(super) fits: Vec<String>,
}

pub(super) struct VisualRules {
    pub(super) fit_rules: Vec<FitRule>,
    pub(super) wet_kinds: Vec<&'static str>,
    pub(super) wet_names: Vec<&'static str>,
    pub(super) stage_kinds: Vec<&'static str>,
    pub(super) stage_label: &'static str,
}

pub(super) static VISUAL_RULES: LazyLock<VisualRules> = LazyLock::new(|| {
    let split =
        |s: &'static str| -> Vec<&'static str> { s.split(',').filter(|t| !t.is_empty()).collect() };
    let mut fit_rules = Vec::new();
    let mut wet_kinds = Vec::new();
    let mut wet_names = Vec::new();
    let mut stage_kinds = Vec::new();
    let mut stage_label = "meshed";
    for line in include_str!("rules.tsv").lines() {
        let mut cols = line.split('\t');
        match (
            cols.next(),
            cols.next(),
            cols.next(),
            cols.next(),
            cols.next(),
        ) {
            (Some("fit"), Some(feature), Some(kinds), Some(names), Some(fits)) => {
                fit_rules.push(FitRule {
                    feature,
                    kind_terms: split(kinds),
                    name_terms: split(names),
                    fits: split(fits).into_iter().map(str::to_owned).collect(),
                });
            }
            (Some("stage"), Some(wk), Some(wn), Some(sk), Some(lbl)) => {
                wet_kinds = split(wk);
                wet_names = split(wn);
                stage_kinds = split(sk);
                stage_label = lbl;
            }
            _ => {}
        }
    }
    VisualRules {
        fit_rules,
        wet_kinds,
        wet_names,
        stage_kinds,
        stage_label,
    }
});

pub(super) fn has_iso_fit_pair(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '/')
        .any(|tok| {
            let Some((hole, external)) = tok.split_once('/') else {
                return false;
            };
            is_hole_zone(hole) && is_external_zone(external)
        })
}

fn is_hole_zone(s: &str) -> bool {
    let letters: String = s.chars().take_while(|c| c.is_ascii_uppercase()).collect();
    let digits = s.strip_prefix(&letters).unwrap_or("");
    !letters.is_empty()
        && letters.len() <= 2
        && !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
}

fn is_external_zone(s: &str) -> bool {
    let letters: String = s.chars().take_while(|c| c.is_ascii_lowercase()).collect();
    let digits = s.strip_prefix(&letters).unwrap_or("");
    !letters.is_empty()
        && letters.len() <= 2
        && !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
}

pub(super) fn node_fit_feature(node: &Node) -> Option<(&'static str, Vec<String>)> {
    if let Some(fit) = node.fact("fit").and_then(Value::text)
        && !fit.trim().is_empty()
    {
        return Some(("fit", vec![fit.trim().to_owned()]));
    }
    let kind = node.of.to_ascii_lowercase();
    let name = node.name.to_ascii_lowercase();
    VISUAL_RULES.fit_rules.iter().find_map(|rule| {
        let hit = rule.kind_terms.iter().any(|t| kind.contains(t))
            || rule.name_terms.iter().any(|t| name.contains(t));
        hit.then(|| (rule.feature, rule.fits.clone()))
    })
}

pub(super) fn is_wet_assembly(design: &Design) -> bool {
    if design.root.hint("cad", "level").is_some() {
        return true;
    }
    design.root.walk().any(|node| {
        let kind = node.of.to_ascii_lowercase();
        let name = node.name.to_ascii_lowercase();
        VISUAL_RULES.wet_kinds.iter().any(|t| kind.contains(t))
            || VISUAL_RULES.wet_names.iter().any(|t| name.contains(t))
    })
}

pub(super) fn has_stage_pair(design: &Design) -> bool {
    let stages = design
        .root
        .walk()
        .filter(|node| {
            let kind = node.of.to_ascii_lowercase();
            VISUAL_RULES.stage_kinds.iter().any(|t| kind.contains(t))
        })
        .count();
    stages >= 2
}
