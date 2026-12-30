#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rewrite {
    WrapListWithKind(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HintStatus {
    Active,
    Deprecated {
        since: &'static str,
        into: &'static str,
        note: &'static str,
        rewrite: Rewrite,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HintSpec {
    pub(crate) name: &'static str,
    pub(crate) status: HintStatus,
}

const fn active(name: &'static str) -> HintSpec {
    HintSpec {
        name,
        status: HintStatus::Active,
    }
}

pub(crate) const CAD_HINTS: &[HintSpec] = &[
    active("standard"),
    active("defaults"),
    active("layer"),
    active("layers"),
    active("font"),
    active("lean"),
    active("views"),
    active("sections"),
    active("scale"),
    active("turn"),
    active("hidden"),
    active("dims"),
    active("at"),
    active("whole"),
    active("circles"),
    active("throat"),
    active("sheet"),
    active("frame"),
    active("title"),
    active("hatch"),
    active("tables"),
    active("notes"),
    active("parts"),
    active("limits"),
    active("tolerances"),
    active("marks"),
    active("details"),
    active("aux"),
    active("projection"),
    active("lines"),
    active("thread"),
    active("section_path"),
    active("open"),
    active("opens"),
    active("medium"),
    HintSpec {
        name: "oil",
        status: HintStatus::Deprecated {
            since: "0.2",
            into: "medium",
            note: "use cad.medium for any liquid, gas, or bulk medium",
            rewrite: Rewrite::WrapListWithKind("oil"),
        },
    },
    active("language"),
    active("corner"),
    active("heading"),
    active("short"),
    active("short_in"),
    active("roughness"),
    active("general"),
    active("edges"),
    active("half"),
    active("style"),
    active("auto"),
    active("centres"),
    active("slant"),
    active("numbers"),
    active("together"),
    active("shafts"),
    active("requirements"),
    active("sheets"),
    active("kind"),
    active("heat"),
    active("accuracy"),
    active("cast"),
    active("teeth"),
    active("shaded"),
    active("thru"),
    active("ring"),
    active("carries"),
    active("zones"),
    active("tolerance_table"),
    active("picture"),
    active("mend"),
    active("iso2768"),
    active("finish"),
    active("hex"),
    active("hex_both"),
    active("split"),
    active("rolling"),
    active("slope"),
    active("phantom"),
    active("margins"),
    active("knurl"),
];

#[must_use]
pub(crate) fn cad_hint_spec(name: &str) -> Option<&'static HintSpec> {
    CAD_HINTS.iter().find(|spec| spec.name == name)
}

#[must_use]
pub(crate) fn deprecated_cad_hint(
    name: &str,
) -> Option<(&'static str, &'static str, &'static str, Rewrite)> {
    match cad_hint_spec(name)?.status {
        HintStatus::Active => None,
        HintStatus::Deprecated {
            since,
            into,
            note,
            rewrite,
        } => Some((since, into, note, rewrite)),
    }
}

#[must_use]
pub(crate) fn deprecation_message(name: &str) -> Option<String> {
    let (since, into, note, _) = deprecated_cad_hint(name)?;
    Some(format!(
        "cad.{name} is deprecated since {since}; use cad.{into} ({note}) \u{2014} run arc check --fix"
    ))
}
