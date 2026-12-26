use arc_solid::Pose;
use serde::{Deserialize, Serialize};

use super::Node;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldFrame {
    pub origin: [f64; 3],
    pub u: [f64; 3],
    pub v: [f64; 3],
    pub normal: [f64; 3],
}

impl WorldFrame {
    #[must_use]
    pub const fn from_pose(pose: &Pose) -> Self {
        Self {
            origin: [pose.at.x, pose.at.y, pose.at.z],
            u: [pose.x.x, pose.x.y, pose.x.z],
            v: [pose.y.x, pose.y.y, pose.y.z],
            normal: [pose.z.x, pose.z.y, pose.z.z],
        }
    }
}

pub(super) fn resolve(node: &mut Node, parent: &Pose) {
    let Some(first) = node.poses.first() else {
        node.frame = None;
        for child in &mut node.nodes {
            resolve(child, parent);
        }
        return;
    };
    let world = parent.then(first);
    node.frame = Some(WorldFrame::from_pose(&world));
    for child in &mut node.nodes {
        resolve(child, &world);
    }
}

impl Node {
    #[must_use]
    pub fn world_frame(&self) -> Option<WorldFrame> {
        self.frame
            .or_else(|| self.poses.first().map(WorldFrame::from_pose))
    }
}
