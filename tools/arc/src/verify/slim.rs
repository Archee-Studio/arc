use std::collections::BTreeMap;

use arc_design::{Assumption, Check, Design, Ground, Node, Tried};
use arc_rules::Verdict;
use arc_solid::{Pose, V3};
use serde::Serialize;

use crate::Checked;
use crate::ask::note::Note;
use crate::folder::record::Problem;
use crate::gap::unchecked::Unchecked;
use crate::verify::Detail;
use crate::verify::cascade;

#[derive(Serialize)]
struct SlimPose<'d> {
    at: &'d V3,
    #[serde(skip_serializing_if = "Option::is_none")]
    x: Option<&'d V3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    y: Option<&'d V3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    z: Option<&'d V3>,
}

impl<'d> SlimPose<'d> {
    fn from_pose(pose: &'d Pose) -> Self {
        Self {
            at: &pose.at,
            x: (pose.x != V3::X).then_some(&pose.x),
            y: (pose.y != V3::Y).then_some(&pose.y),
            z: (pose.z != V3::Z).then_some(&pose.z),
        }
    }
}

#[derive(Serialize)]
struct SlimNode<'d> {
    name: &'d str,
    of: &'d str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    poses: Vec<SlimPose<'d>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    nodes: Vec<Self>,
}

impl<'d> SlimNode<'d> {
    fn from_node(node: &'d Node) -> Self {
        let poses = if node.poses.as_slice() == [Pose::default()] {
            Vec::new()
        } else {
            node.poses.iter().map(SlimPose::from_pose).collect()
        };
        let nodes = node.nodes.iter().map(Self::from_node).collect();
        Self {
            name: &node.name,
            of: &node.of,
            poses,
            nodes,
        }
    }
}

#[derive(Serialize)]
struct SlimCheck<'d> {
    path: &'d str,
    test: &'d str,
    detail: &'d str,
    say: Option<&'d str>,
    pass: bool,
    file: &'d str,
    line: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    tried: Option<&'d Tried>,
}

impl<'d> SlimCheck<'d> {
    fn from_check(check: &'d Check) -> Self {
        Self {
            path: &check.path,
            test: &check.test,
            detail: &check.detail,
            say: check.say.as_deref(),
            pass: check.pass,
            file: &check.file,
            line: check.line,
            tried: check.tried.as_deref(),
        }
    }
}

#[derive(Serialize)]
pub(super) struct SlimDesign<'d> {
    arc: &'d str,
    file: &'d str,
    root: SlimNode<'d>,
    checks: Vec<SlimCheck<'d>>,
    #[serde(skip_serializing_if = "<[(String, String)]>::is_empty")]
    overlaps: &'d [(String, String)],
    #[serde(skip_serializing_if = "<[Ground]>::is_empty")]
    origins: &'d [Ground],
}

impl<'d> SlimDesign<'d> {
    pub(super) fn from_design(design: &'d Design) -> Self {
        Self {
            arc: &design.arc,
            file: &design.file,
            root: SlimNode::from_node(&design.root),
            checks: design.checks.iter().map(SlimCheck::from_check).collect(),
            overlaps: &design.overlaps,
            origins: &design.origins,
        }
    }
}

#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum DesignView<'d> {
    Slim(SlimDesign<'d>),
    Full(&'d Design),
}

impl<'d> DesignView<'d> {
    pub(super) fn of(design: &'d Design, detail: Detail) -> Self {
        match detail {
            Detail::Slim => Self::Slim(SlimDesign::from_design(design)),
            Detail::Full => Self::Full(design),
        }
    }
}

#[derive(Serialize)]
struct SlimWhole<'d> {
    pass: bool,
    designs: BTreeMap<&'d str, SlimDesign<'d>>,
    problems: Vec<&'d Problem>,
    #[serde(skip_serializing_if = "cascade::is_zero")]
    suppressed_cascades: usize,
    notes: &'d [Note],
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    assumptions: &'d BTreeMap<String, Vec<Assumption>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    unchecked: &'d BTreeMap<String, Vec<Unchecked>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    rules: &'d BTreeMap<String, Vec<Verdict>>,
}

#[derive(Serialize)]
struct FullWhole<'d> {
    pass: bool,
    #[serde(flatten)]
    found: &'d Checked,
}

pub(super) struct Folder<'d> {
    pub(super) pass: bool,
    pub(super) found: &'d Checked,
}

pub(super) fn folder_json(
    folder: Folder<'_>,
    detail: Detail,
    cascade_mode: cascade::Errors,
) -> Result<String, String> {
    let Folder { pass, found } = folder;
    let text = match detail {
        Detail::Slim => {
            let designs = found
                .designs
                .iter()
                .map(|(name, design)| (name.as_str(), SlimDesign::from_design(design)))
                .collect();
            let filtered = cascade::filter_with(&found.problems, detail, cascade_mode);
            let whole = SlimWhole {
                pass,
                designs,
                problems: filtered.shown,
                suppressed_cascades: filtered.suppressed,
                notes: &found.notes,
                assumptions: &found.assumptions,
                unchecked: &found.unchecked,
                rules: &found.rules,
            };
            serde_json::to_string(&whole)
        }
        Detail::Full => {
            let whole = FullWhole { pass, found };
            serde_json::to_string(&whole)
        }
    }
    .map_err(|err| format!("{err}\n"))?;
    Ok(format!("{text}\n"))
}
