use std::f64::consts::PI;

use crate::geom::brep::{
    validate_positive, BrepArena, EdgeCurve, FacePatch, Solid, SolidId, SolidKind, Surface,
};
use crate::geom::error::GeomError;
use crate::geom::math::{Aabb3, Transform3, Vec3};
use crate::geom::topo::TopoLineage;

impl BrepArena {
    pub fn make_cylinder(
        &mut self,
        op_ir_id: &str,
        radius: f64,
        height: f64,
        pose: Transform3,
    ) -> Result<SolidId, GeomError> {
        validate_positive("radius", radius)?;
        validate_positive("height", height)?;
        let solid_topo = TopoLineage::root(op_ir_id, "cylinder.solid", "body")?;
        self.claim_topo(solid_topo.id)?;
        let solid_id = self.next_solid_id()?;

        let axis = pose.apply_vector(Vec3::UNIT_Z);
        let base_origin = pose.apply_point(Vec3::ZERO);
        let top_origin = pose.apply_point(Vec3::new(0.0, 0.0, height));
        let u_axis = pose.apply_vector(Vec3::UNIT_X);
        let v_axis = pose.apply_vector(Vec3::UNIT_Y);

        let v_bot = self.insert_vertex(
            TopoLineage::root(op_ir_id, "cylinder.seam.bottom", "v0")?,
            pose.apply_point(Vec3::new(radius, 0.0, 0.0)),
        )?;
        let v_top = self.insert_vertex(
            TopoLineage::root(op_ir_id, "cylinder.seam.top", "v1")?,
            pose.apply_point(Vec3::new(radius, 0.0, height)),
        )?;

        let e_bot = self.insert_edge(
            TopoLineage::root(op_ir_id, "cylinder.edge.bottom", "loop")?,
            v_bot,
            v_bot,
            EdgeCurve::CircleArc {
                center: base_origin,
                axis,
                radius,
                theta_start: 0.0,
                theta_end: 2.0 * PI,
            },
        )?;
        let e_top = self.insert_edge(
            TopoLineage::root(op_ir_id, "cylinder.edge.top", "loop")?,
            v_top,
            v_top,
            EdgeCurve::CircleArc {
                center: top_origin,
                axis,
                radius,
                theta_start: 0.0,
                theta_end: 2.0 * PI,
            },
        )?;
        let e_seam = self.insert_edge(
            TopoLineage::root(op_ir_id, "cylinder.edge.seam", "axial")?,
            v_bot,
            v_top,
            EdgeCurve::Line,
        )?;

        let f_side = self.insert_face(
            solid_id,
            TopoLineage::root(op_ir_id, "cylinder.side", "outer")?,
            Surface::Cylinder { origin: base_origin, axis, radius, outward: true },
            FacePatch::Band { z_min: 0.0, z_max: height, theta_start: 0.0, theta_end: 2.0 * PI },
            vec![e_bot, e_top, e_seam],
        )?;
        let f_bot = self.insert_face(
            solid_id,
            TopoLineage::root(op_ir_id, "cylinder.cap.bottom", "z0")?,
            Surface::Plane { origin: base_origin, normal: -axis, u_axis, v_axis: -v_axis },
            FacePatch::Disk { radius, theta_start: 0.0, theta_end: 2.0 * PI },
            vec![e_bot],
        )?;
        let f_top = self.insert_face(
            solid_id,
            TopoLineage::root(op_ir_id, "cylinder.cap.top", "z1")?,
            Surface::Plane { origin: top_origin, normal: axis, u_axis, v_axis },
            FacePatch::Disk { radius, theta_start: 0.0, theta_end: 2.0 * PI },
            vec![e_top],
        )?;

        let local_aabb = Aabb3::try_new(
            Vec3::new(-radius, -radius, 0.0),
            Vec3::new(radius, radius, height),
        )?;
        self.push_solid(Solid {
            id: solid_id,
            topo: solid_topo,
            kind: SolidKind::Cylinder { radius, height },
            pose,
            faces: vec![f_side, f_bot, f_top],
            aabb: pose.apply_aabb(local_aabb),
        });
        Ok(solid_id)
    }

    pub fn make_tube(
        &mut self,
        op_ir_id: &str,
        inner_radius: f64,
        outer_radius: f64,
        height: f64,
        pose: Transform3,
    ) -> Result<SolidId, GeomError> {
        validate_positive("height", height)?;
        if !inner_radius.is_finite()
            || !outer_radius.is_finite()
            || inner_radius <= 0.0
            || outer_radius <= inner_radius
        {
            return Err(GeomError::InvalidTubeRadii { inner: inner_radius, outer: outer_radius });
        }
        let solid_topo = TopoLineage::root(op_ir_id, "tube.solid", "body")?;
        self.claim_topo(solid_topo.id)?;
        let solid_id = self.next_solid_id()?;

        let axis = pose.apply_vector(Vec3::UNIT_Z);
        let base_origin = pose.apply_point(Vec3::ZERO);
        let top_origin = pose.apply_point(Vec3::new(0.0, 0.0, height));
        let u_axis = pose.apply_vector(Vec3::UNIT_X);
        let v_axis = pose.apply_vector(Vec3::UNIT_Y);

        let v_ob = self.insert_vertex(
            TopoLineage::root(op_ir_id, "tube.seam.outer_bottom", "v0")?,
            pose.apply_point(Vec3::new(outer_radius, 0.0, 0.0)),
        )?;
        let v_ot = self.insert_vertex(
            TopoLineage::root(op_ir_id, "tube.seam.outer_top", "v1")?,
            pose.apply_point(Vec3::new(outer_radius, 0.0, height)),
        )?;
        let v_ib = self.insert_vertex(
            TopoLineage::root(op_ir_id, "tube.seam.inner_bottom", "v2")?,
            pose.apply_point(Vec3::new(inner_radius, 0.0, 0.0)),
        )?;
        let v_it = self.insert_vertex(
            TopoLineage::root(op_ir_id, "tube.seam.inner_top", "v3")?,
            pose.apply_point(Vec3::new(inner_radius, 0.0, height)),
        )?;

        let e_ob = self.insert_edge(
            TopoLineage::root(op_ir_id, "tube.edge.outer_bottom", "loop")?,
            v_ob,
            v_ob,
            EdgeCurve::CircleArc {
                center: base_origin,
                axis,
                radius: outer_radius,
                theta_start: 0.0,
                theta_end: 2.0 * PI,
            },
        )?;
        let e_ot = self.insert_edge(
            TopoLineage::root(op_ir_id, "tube.edge.outer_top", "loop")?,
            v_ot,
            v_ot,
            EdgeCurve::CircleArc {
                center: top_origin,
                axis,
                radius: outer_radius,
                theta_start: 0.0,
                theta_end: 2.0 * PI,
            },
        )?;
        let e_ib = self.insert_edge(
            TopoLineage::root(op_ir_id, "tube.edge.inner_bottom", "loop")?,
            v_ib,
            v_ib,
            EdgeCurve::CircleArc {
                center: base_origin,
                axis,
                radius: inner_radius,
                theta_start: 0.0,
                theta_end: 2.0 * PI,
            },
        )?;
        let e_it = self.insert_edge(
            TopoLineage::root(op_ir_id, "tube.edge.inner_top", "loop")?,
            v_it,
            v_it,
            EdgeCurve::CircleArc {
                center: top_origin,
                axis,
                radius: inner_radius,
                theta_start: 0.0,
                theta_end: 2.0 * PI,
            },
        )?;
        let e_outer_seam = self.insert_edge(
            TopoLineage::root(op_ir_id, "tube.edge.outer_seam", "axial")?,
            v_ob,
            v_ot,
            EdgeCurve::Line,
        )?;
        let e_inner_seam = self.insert_edge(
            TopoLineage::root(op_ir_id, "tube.edge.inner_seam", "axial")?,
            v_ib,
            v_it,
            EdgeCurve::Line,
        )?;

        let f_outer = self.insert_face(
            solid_id,
            TopoLineage::root(op_ir_id, "tube.wall.outer", "outer")?,
            Surface::Cylinder { origin: base_origin, axis, radius: outer_radius, outward: true },
            FacePatch::Band { z_min: 0.0, z_max: height, theta_start: 0.0, theta_end: 2.0 * PI },
            vec![e_ob, e_ot, e_outer_seam],
        )?;
        let f_inner = self.insert_face(
            solid_id,
            TopoLineage::root(op_ir_id, "tube.wall.inner", "bore")?,
            Surface::Cylinder { origin: base_origin, axis, radius: inner_radius, outward: false },
            FacePatch::Band { z_min: 0.0, z_max: height, theta_start: 0.0, theta_end: 2.0 * PI },
            vec![e_ib, e_it, e_inner_seam],
        )?;
        let f_bot = self.insert_face(
            solid_id,
            TopoLineage::root(op_ir_id, "tube.cap.bottom", "z0")?,
            Surface::Plane { origin: base_origin, normal: -axis, u_axis, v_axis: -v_axis },
            FacePatch::Annulus { inner_radius, outer_radius, theta_start: 0.0, theta_end: 2.0 * PI },
            vec![e_ob, e_ib],
        )?;
        let f_top = self.insert_face(
            solid_id,
            TopoLineage::root(op_ir_id, "tube.cap.top", "z1")?,
            Surface::Plane { origin: top_origin, normal: axis, u_axis, v_axis },
            FacePatch::Annulus { inner_radius, outer_radius, theta_start: 0.0, theta_end: 2.0 * PI },
            vec![e_ot, e_it],
        )?;

        let local_aabb = Aabb3::try_new(
            Vec3::new(-outer_radius, -outer_radius, 0.0),
            Vec3::new(outer_radius, outer_radius, height),
        )?;
        self.push_solid(Solid {
            id: solid_id,
            topo: solid_topo,
            kind: SolidKind::Tube { inner_radius, outer_radius, height },
            pose,
            faces: vec![f_outer, f_inner, f_bot, f_top],
            aabb: pose.apply_aabb(local_aabb),
        });
        Ok(solid_id)
    }

    pub fn make_frustum(
        &mut self,
        op_ir_id: &str,
        base_radius: f64,
        top_radius: f64,
        height: f64,
        pose: Transform3,
    ) -> Result<SolidId, GeomError> {
        validate_positive("height", height)?;
        if !base_radius.is_finite()
            || !top_radius.is_finite()
            || base_radius < 0.0
            || top_radius < 0.0
            || (base_radius == 0.0 && top_radius == 0.0)
        {
            return Err(GeomError::InvalidFrustumRadii { base: base_radius, top: top_radius });
        }
        let solid_topo = TopoLineage::root(op_ir_id, "frustum.solid", "body")?;
        self.claim_topo(solid_topo.id)?;
        let solid_id = self.next_solid_id()?;

        let axis = pose.apply_vector(Vec3::UNIT_Z);
        let base_origin = pose.apply_point(Vec3::ZERO);
        let top_origin = pose.apply_point(Vec3::new(0.0, 0.0, height));
        let u_axis = pose.apply_vector(Vec3::UNIT_X);
        let v_axis = pose.apply_vector(Vec3::UNIT_Y);

        let v_bot = self.insert_vertex(
            TopoLineage::root(op_ir_id, "frustum.seam.bottom", "v0")?,
            pose.apply_point(Vec3::new(base_radius, 0.0, 0.0)),
        )?;
        let v_top = self.insert_vertex(
            TopoLineage::root(op_ir_id, "frustum.seam.top", "v1")?,
            pose.apply_point(Vec3::new(top_radius, 0.0, height)),
        )?;

        let mut side_edges = Vec::new();
        let mut faces = Vec::new();
        let mut opt_bot_edge = None;
        let mut opt_top_edge = None;

        if base_radius > 0.0 {
            let e_bot = self.insert_edge(
                TopoLineage::root(op_ir_id, "frustum.edge.bottom", "loop")?,
                v_bot,
                v_bot,
                EdgeCurve::CircleArc {
                    center: base_origin,
                    axis,
                    radius: base_radius,
                    theta_start: 0.0,
                    theta_end: 2.0 * PI,
                },
            )?;
            side_edges.push(e_bot);
            opt_bot_edge = Some(e_bot);
        }
        if top_radius > 0.0 {
            let e_top = self.insert_edge(
                TopoLineage::root(op_ir_id, "frustum.edge.top", "loop")?,
                v_top,
                v_top,
                EdgeCurve::CircleArc {
                    center: top_origin,
                    axis,
                    radius: top_radius,
                    theta_start: 0.0,
                    theta_end: 2.0 * PI,
                },
            )?;
            side_edges.push(e_top);
            opt_top_edge = Some(e_top);
        }
        let e_seam = self.insert_edge(
            TopoLineage::root(op_ir_id, "frustum.edge.seam", "meridian")?,
            v_bot,
            v_top,
            EdgeCurve::Line,
        )?;
        side_edges.push(e_seam);

        let f_side = self.insert_face(
            solid_id,
            TopoLineage::root(op_ir_id, "frustum.side", "conical")?,
            Surface::Cone { base_origin, axis, base_radius, top_radius, height, outward: true },
            FacePatch::Band { z_min: 0.0, z_max: height, theta_start: 0.0, theta_end: 2.0 * PI },
            side_edges,
        )?;
        faces.push(f_side);

        if let Some(e_bot) = opt_bot_edge {
            faces.push(self.insert_face(
                solid_id,
                TopoLineage::root(op_ir_id, "frustum.cap.bottom", "z0")?,
                Surface::Plane { origin: base_origin, normal: -axis, u_axis, v_axis: -v_axis },
                FacePatch::Disk { radius: base_radius, theta_start: 0.0, theta_end: 2.0 * PI },
                vec![e_bot],
            )?);
        }
        if let Some(e_top) = opt_top_edge {
            faces.push(self.insert_face(
                solid_id,
                TopoLineage::root(op_ir_id, "frustum.cap.top", "z1")?,
                Surface::Plane { origin: top_origin, normal: axis, u_axis, v_axis },
                FacePatch::Disk { radius: top_radius, theta_start: 0.0, theta_end: 2.0 * PI },
                vec![e_top],
            )?);
        }

        let max_r = base_radius.max(top_radius);
        let local_aabb = Aabb3::try_new(
            Vec3::new(-max_r, -max_r, 0.0),
            Vec3::new(max_r, max_r, height),
        )?;
        self.push_solid(Solid {
            id: solid_id,
            topo: solid_topo,
            kind: SolidKind::Frustum { base_radius, top_radius, height },
            pose,
            faces,
            aabb: pose.apply_aabb(local_aabb),
        });
        Ok(solid_id)
    }
}
