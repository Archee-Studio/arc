use crate::geom::brep::{BrepArena, FaceId, FacePatch};
use crate::geom::error::GeomError;
use crate::geom::topo::TopoId;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SplitAxis {
    Axial(f64),
    Azimuthal(f64),
    ParamU(f64),
    ParamV(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitResult {
    pub parent_topo_id: TopoId,
    pub children: [FaceId; 2],
    pub child_topo_ids: [TopoId; 2],
}

fn split_param(axis: SplitAxis) -> f64 {
    match axis {
        SplitAxis::Axial(t)
        | SplitAxis::Azimuthal(t)
        | SplitAxis::ParamU(t)
        | SplitAxis::ParamV(t) => t,
    }
}

fn partition_patch(
    face_id: FaceId,
    axis: SplitAxis,
    patch: FacePatch,
) -> Result<(FacePatch, FacePatch, &'static str, &'static str), GeomError> {
    match (axis, patch) {
        (SplitAxis::Axial(t), FacePatch::Band { z_min, z_max, theta_start, theta_end }) => {
            let z_mid = z_min + (z_max - z_min) * t;
            Ok((
                FacePatch::Band { z_min, z_max: z_mid, theta_start, theta_end },
                FacePatch::Band { z_min: z_mid, z_max, theta_start, theta_end },
                "axial.neg",
                "axial.pos",
            ))
        }
        (SplitAxis::Azimuthal(t), FacePatch::Band { z_min, z_max, theta_start, theta_end }) => {
            let th_mid = theta_start + (theta_end - theta_start) * t;
            Ok((
                FacePatch::Band { z_min, z_max, theta_start, theta_end: th_mid },
                FacePatch::Band { z_min, z_max, theta_start: th_mid, theta_end },
                "azimuth.neg",
                "azimuth.pos",
            ))
        }
        (SplitAxis::Azimuthal(t), FacePatch::Disk { radius, theta_start, theta_end }) => {
            let th_mid = theta_start + (theta_end - theta_start) * t;
            Ok((
                FacePatch::Disk { radius, theta_start, theta_end: th_mid },
                FacePatch::Disk { radius, theta_start: th_mid, theta_end },
                "azimuth.neg",
                "azimuth.pos",
            ))
        }
        (
            SplitAxis::Azimuthal(t),
            FacePatch::Annulus { inner_radius, outer_radius, theta_start, theta_end },
        ) => {
            let th_mid = theta_start + (theta_end - theta_start) * t;
            Ok((
                FacePatch::Annulus { inner_radius, outer_radius, theta_start, theta_end: th_mid },
                FacePatch::Annulus { inner_radius, outer_radius, theta_start: th_mid, theta_end },
                "azimuth.neg",
                "azimuth.pos",
            ))
        }
        (SplitAxis::ParamU(t), FacePatch::Rect { u_min, u_max, v_min, v_max }) => {
            let u_mid = u_min + (u_max - u_min) * t;
            Ok((
                FacePatch::Rect { u_min, u_max: u_mid, v_min, v_max },
                FacePatch::Rect { u_min: u_mid, u_max, v_min, v_max },
                "u.neg",
                "u.pos",
            ))
        }
        (SplitAxis::ParamV(t), FacePatch::Rect { u_min, u_max, v_min, v_max }) => {
            let v_mid = v_min + (v_max - v_min) * t;
            Ok((
                FacePatch::Rect { u_min, u_max, v_min, v_max: v_mid },
                FacePatch::Rect { u_min, u_max, v_min: v_mid, v_max },
                "v.neg",
                "v.pos",
            ))
        }
        _ => Err(GeomError::UnsupportedSplitAxis { face: face_id }),
    }
}

impl BrepArena {
    pub fn split_face(
        &mut self,
        op_ir_id: &str,
        face_id: FaceId,
        axis: SplitAxis,
    ) -> Result<SplitResult, GeomError> {
        let param = split_param(axis);
        if !param.is_finite() || param <= 0.0 || param >= 1.0 {
            return Err(GeomError::InvalidSplitParameter { parameter: param });
        }

        let (solid_id, parent_topo, surface, patch, boundary_edges, superseded) = {
            let f = self.face(face_id)?;
            (
                f.solid,
                f.topo.clone(),
                f.surface,
                f.patch,
                f.boundary_edges.clone(),
                f.superseded_by,
            )
        };
        if superseded.is_some() {
            return Err(GeomError::FaceAlreadySuperseded { face: face_id });
        }

        let (patch_a, patch_b, tag_a, tag_b) = partition_patch(face_id, axis, patch)?;
        let child_topo_a = parent_topo.split_child(op_ir_id, tag_a, "piece_0")?;
        let child_topo_b = parent_topo.split_child(op_ir_id, tag_b, "piece_1")?;
        let id_a = child_topo_a.id;
        let id_b = child_topo_b.id;

        let f_a = self.insert_face(solid_id, child_topo_a, surface, patch_a, boundary_edges.clone())?;
        let f_b = self.insert_face(solid_id, child_topo_b, surface, patch_b, boundary_edges)?;

        self.face_mut(face_id)?.superseded_by = Some([f_a, f_b]);

        let solid = self.solid_mut(solid_id)?;
        let mut updated = Vec::with_capacity(solid.faces.len() + 1);
        for existing in &solid.faces {
            if *existing == face_id {
                updated.push(f_a);
                updated.push(f_b);
            } else {
                updated.push(*existing);
            }
        }
        solid.faces = updated;

        Ok(SplitResult {
            parent_topo_id: parent_topo.id,
            children: [f_a, f_b],
            child_topo_ids: [id_a, id_b],
        })
    }
}
