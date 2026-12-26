use crate::part::{Bend, DraftFace, Hole, InternalEdge, Part, UndercutFace, Wall};
use crate::profile::{Process, Profile, Thresholds};

pub(crate) fn face(id: u32) -> crate::part::FaceId {
    crate::part::FaceId(id)
}

pub(crate) fn thresholds() -> Thresholds {
    Thresholds {
        min_wall_mm: 2.0,
        min_internal_fillet_mm: 1.0,
        max_hole_depth_ratio: 8.0,
        min_draft_deg: 1.0,
        max_undercut_area_mm2: 0.0,
        min_bend_radius_ratio: 1.0,
    }
}

pub(crate) fn profile() -> Profile {
    Profile::new(
        "sample shop",
        Process::InjectionMoulding,
        "PA66",
        thresholds(),
    )
}

pub(crate) fn part_with_wall(thickness_mm: f64) -> Part {
    let mut part = Part::new("wall");
    part.walls = vec![Wall {
        face_a: face(1),
        face_b: face(2),
        thickness_mm,
    }];
    part
}

pub(crate) fn part_with_fillet(radius_mm: f64) -> Part {
    let mut part = Part::new("fillet");
    part.internal_edges = vec![InternalEdge {
        face: face(3),
        radius_mm,
    }];
    part
}

pub(crate) fn part_with_hole(diameter_mm: f64, depth_mm: f64) -> Part {
    let mut part = Part::new("hole");
    part.holes = vec![Hole {
        feature: "hole.host".to_owned(),
        diameter_mm,
        depth_mm,
    }];
    part
}

pub(crate) fn part_with_draft(angle_deg: f64) -> Part {
    let mut part = Part::new("draft");
    part.draft_faces = vec![DraftFace {
        face: face(4),
        angle_deg,
    }];
    part
}

pub(crate) fn part_with_undercut(area_mm2: f64) -> Part {
    let mut part = Part::new("undercut");
    part.undercut_faces = vec![UndercutFace {
        face: face(5),
        area_mm2,
    }];
    part
}

pub(crate) fn part_with_bend(inside_radius_mm: f64, thickness_mm: f64) -> Part {
    let mut part = Part::new("bend");
    part.bends = vec![Bend {
        feature: "bend.edge".to_owned(),
        inside_radius_mm,
        thickness_mm,
    }];
    part
}

pub(crate) fn everything() -> Part {
    let mut part = Part::new("everything");
    part.walls = vec![Wall {
        face_a: face(1),
        face_b: face(2),
        thickness_mm: 1.5,
    }];
    part.internal_edges = vec![InternalEdge {
        face: face(3),
        radius_mm: 0.5,
    }];
    part.holes = vec![Hole {
        feature: "hole.host".to_owned(),
        diameter_mm: 5.0,
        depth_mm: 50.0,
    }];
    part.draft_faces = vec![DraftFace {
        face: face(4),
        angle_deg: 0.25,
    }];
    part.undercut_faces = vec![UndercutFace {
        face: face(5),
        area_mm2: 12.0,
    }];
    part.bends = vec![Bend {
        feature: "bend.edge".to_owned(),
        inside_radius_mm: 0.4,
        thickness_mm: 1.0,
    }];
    part
}
