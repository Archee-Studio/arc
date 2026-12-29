use crate::geom::brep::{
    validate_positive, BrepArena, EdgeCurve, FacePatch, Solid, SolidId, SolidKind, Surface,
};
use crate::geom::error::GeomError;
use crate::geom::math::{Aabb3, Transform3, Vec3};
use crate::geom::topo::TopoLineage;

impl BrepArena {
    pub fn make_box(
        &mut self,
        op_ir_id: &str,
        size: Vec3,
        pose: Transform3,
    ) -> Result<SolidId, GeomError> {
        validate_positive("size.x", size.x)?;
        validate_positive("size.y", size.y)?;
        validate_positive("size.z", size.z)?;

        let solid_topo = TopoLineage::root(op_ir_id, "box.solid", "body")?;
        self.claim_topo(solid_topo.id)?;
        let hx = 0.5 * size.x;
        let hy = 0.5 * size.y;
        let hz = 0.5 * size.z;

        let local_corners = [
            Vec3::new(-hx, -hy, -hz),
            Vec3::new(hx, -hy, -hz),
            Vec3::new(hx, hy, -hz),
            Vec3::new(-hx, hy, -hz),
            Vec3::new(-hx, -hy, hz),
            Vec3::new(hx, -hy, hz),
            Vec3::new(hx, hy, hz),
            Vec3::new(-hx, hy, hz),
        ];
        let mut vids = Vec::with_capacity(8);
        for (idx, pt) in local_corners.iter().copied().enumerate() {
            let tag = format!("c{idx}");
            let vid = self.insert_vertex(
                TopoLineage::root(op_ir_id, "box.vertex", &tag)?,
                pose.apply_point(pt),
            )?;
            vids.push(vid);
        }

        let edge_pairs: [(usize, usize, &str); 12] = [
            (0, 1, "e01"),
            (1, 2, "e12"),
            (2, 3, "e23"),
            (3, 0, "e30"),
            (4, 5, "e45"),
            (5, 6, "e56"),
            (6, 7, "e67"),
            (7, 4, "e74"),
            (0, 4, "e04"),
            (1, 5, "e15"),
            (2, 6, "e26"),
            (3, 7, "e37"),
        ];
        let mut eids = Vec::with_capacity(12);
        for (a, b, tag) in edge_pairs {
            let va = vids.get(a).copied().ok_or(GeomError::IndexOverflow)?;
            let vb = vids.get(b).copied().ok_or(GeomError::IndexOverflow)?;
            let eid = self.insert_edge(
                TopoLineage::root(op_ir_id, "box.edge", tag)?,
                va,
                vb,
                EdgeCurve::Line,
            )?;
            eids.push(eid);
        }

        let solid_id = SolidId(u32::try_from(self.solid_count()).ok().ok_or(GeomError::IndexOverflow)?);
        let face_specs = [
            (
                "box.face.pos_x",
                "px",
                Vec3::new(hx, 0.0, 0.0),
                Vec3::UNIT_X,
                Vec3::UNIT_Y,
                Vec3::UNIT_Z,
                (-hy, hy, -hz, hz),
                [1usize, 10, 5, 9],
            ),
            (
                "box.face.neg_x",
                "nx",
                Vec3::new(-hx, 0.0, 0.0),
                -Vec3::UNIT_X,
                -Vec3::UNIT_Y,
                Vec3::UNIT_Z,
                (-hy, hy, -hz, hz),
                [3, 8, 7, 11],
            ),
            (
                "box.face.pos_y",
                "py",
                Vec3::new(0.0, hy, 0.0),
                Vec3::UNIT_Y,
                -Vec3::UNIT_X,
                Vec3::UNIT_Z,
                (-hx, hx, -hz, hz),
                [2, 11, 6, 10],
            ),
            (
                "box.face.neg_y",
                "ny",
                Vec3::new(0.0, -hy, 0.0),
                -Vec3::UNIT_Y,
                Vec3::UNIT_X,
                Vec3::UNIT_Z,
                (-hx, hx, -hz, hz),
                [0, 9, 4, 8],
            ),
            (
                "box.face.pos_z",
                "pz",
                Vec3::new(0.0, 0.0, hz),
                Vec3::UNIT_Z,
                Vec3::UNIT_X,
                Vec3::UNIT_Y,
                (-hx, hx, -hy, hy),
                [4, 5, 6, 7],
            ),
            (
                "box.face.neg_z",
                "nz",
                Vec3::new(0.0, 0.0, -hz),
                -Vec3::UNIT_Z,
                Vec3::UNIT_X,
                -Vec3::UNIT_Y,
                (-hx, hx, -hy, hy),
                [0, 3, 2, 1],
            ),
        ];

        let mut faces = Vec::with_capacity(6);
        for (sem, disc, local_orig, local_n, local_u, local_v, (u_min, u_max, v_min, v_max), edge_idxs) in
            face_specs
        {
            let mut boundary = Vec::with_capacity(4);
            for ei in edge_idxs {
                boundary.push(eids.get(ei).copied().ok_or(GeomError::IndexOverflow)?);
            }
            let fid = self.insert_face(
                solid_id,
                TopoLineage::root(op_ir_id, sem, disc)?,
                Surface::Plane {
                    origin: pose.apply_point(local_orig),
                    normal: pose.apply_vector(local_n),
                    u_axis: pose.apply_vector(local_u),
                    v_axis: pose.apply_vector(local_v),
                },
                FacePatch::Rect { u_min, u_max, v_min, v_max },
                boundary,
            )?;
            faces.push(fid);
        }

        let local_aabb = Aabb3::try_new(Vec3::new(-hx, -hy, -hz), Vec3::new(hx, hy, hz))?;
        let aabb = pose.apply_aabb(local_aabb);
        self.push_solid(Solid {
            id: solid_id,
            topo: solid_topo,
            kind: SolidKind::Box { size },
            pose,
            faces,
            aabb,
        });
        Ok(solid_id)
    }
}
