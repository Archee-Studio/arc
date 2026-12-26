use arc_mesh::Skin;
use arc_solid::V3;

use super::lex::{Entity, StepData, parse_entities};
use super::surf::{
    ArcDir, FaceMesh, Frame, detect_angle_scale_rad, detect_unit_scale_mm, extract_header,
    push_cone_or_band, push_uv_sphere, push_uv_torus, sample_arc, sample_circle,
};
use super::{StepBounds, StepError, StepFace, StepFaceKind, StepRef, StepSurface, StepSurfaceKind};

#[derive(Clone, Copy, Debug)]
enum Sense {
    Forward,
    Reverse,
}

#[derive(Clone, Copy)]
struct ParseCtx<'a> {
    data: &'a StepData<'a>,
    scale: f64,
    angle_scale: f64,
}

impl<'a> ParseCtx<'a> {
    #[inline]
    fn point(self, id: u32) -> Option<V3> {
        let p = *self.data.points.get(usize::try_from(id).ok()?)?;
        Some(p * self.scale)
    }

    #[inline]
    fn dir(self, id: u32) -> Option<V3> {
        self.data.dirs.get(usize::try_from(id).ok()?).copied()
    }

    #[inline]
    fn vert(self, id: u32) -> Option<V3> {
        let pid = *self.data.verts.get(usize::try_from(id).ok()?)?;
        self.point(pid)
    }

    #[inline]
    fn frame(self, id: u32) -> Option<Frame> {
        let rf = *self.data.frames.get(usize::try_from(id).ok()?)?;
        let origin = self.point(rf.origin).unwrap_or_default();
        let axis = self.dir(rf.axis).unwrap_or(V3::Z);
        let raw_ref = rf
            .ref_dir
            .and_then(|rid| self.dir(rid))
            .unwrap_or_else(|| axis.normal());
        let proj = raw_ref - axis * raw_ref.dot(axis);
        let ref_dir = if proj.size() > 1e-12 {
            proj.unit()
        } else {
            axis.normal()
        };
        Some(Frame {
            origin,
            axis,
            ref_dir,
        })
    }

    #[inline]
    fn entity(self, id: u32) -> Option<&'a Entity> {
        self.data.entities.get(usize::try_from(id).ok()?)
    }
}

fn split_sections(src: &str) -> Result<(&str, &str), StepError> {
    let head_pos = src.find("ISO-10303-21;").ok_or(StepError::MissingHeader)?;
    let rest = src.get(head_pos..).ok_or(StepError::MissingHeader)?;
    let h_start = rest.find("HEADER;").ok_or(StepError::MissingHeader)?;
    let after_h = rest.get(h_start + 7..).ok_or(StepError::MissingHeader)?;
    let h_end = after_h.find("ENDSEC;").ok_or(StepError::MissingHeader)?;
    let header = after_h.get(..h_end).ok_or(StepError::MissingHeader)?;
    let after_h_end = after_h.get(h_end + 7..).ok_or(StepError::MissingData)?;
    let d_start = after_h_end.find("DATA;").ok_or(StepError::MissingData)?;
    let after_d = after_h_end
        .get(d_start + 5..)
        .ok_or(StepError::MissingData)?;
    let d_end = after_d.find("ENDSEC;").ok_or(StepError::MissingData)?;
    let data = after_d.get(..d_end).ok_or(StepError::MissingData)?;
    Ok((header, data))
}

fn edge_points(ctx: ParseCtx<'_>, edge_id: u32, sense: Sense, out: &mut Vec<V3>) {
    let Some(Entity::EdgeCurve(edge)) = ctx.entity(edge_id) else {
        return;
    };
    let a = edge.a.and_then(|vid| ctx.vert(vid));
    let b = edge.b.and_then(|vid| ctx.vert(vid));
    let forward = matches!(sense, Sense::Forward) == edge.same;
    if let Some(cid) = edge.curve
        && let Some(curve) = ctx.entity(cid)
    {
        match *curve {
            Entity::Circle {
                frame: fid,
                radius: r_raw,
            } => {
                if let Some(frame) = ctx.frame(fid) {
                    let radius = r_raw * ctx.scale;
                    if radius.is_finite() && radius > 0.0 {
                        if a == b {
                            let mut ring = sample_circle(frame, radius);
                            if !forward {
                                ring.reverse();
                            }
                            for p in ring {
                                push_dedup(out, p);
                            }
                            return;
                        }
                        if let (Some(p1), Some(p2)) = (a, b) {
                            let (start, end) = if matches!(sense, Sense::Forward) {
                                (p1, p2)
                            } else {
                                (p2, p1)
                            };
                            let way = if forward {
                                ArcDir::Forward
                            } else {
                                ArcDir::Reverse
                            };
                            let pts = sample_arc(frame, radius, start, end, way);
                            for p in pts {
                                push_dedup(out, p);
                            }
                            return;
                        }
                    }
                }
            }
            Entity::CurvePts(span) => {
                let ids = ctx.data.ref_slice(span);
                if ids.len() >= 2 {
                    if forward {
                        for &pid in ids {
                            if let Some(p) = ctx.point(pid) {
                                push_dedup(out, p);
                            }
                        }
                    } else {
                        for &pid in ids.iter().rev() {
                            if let Some(p) = ctx.point(pid) {
                                push_dedup(out, p);
                            }
                        }
                    }
                    return;
                }
            }
            _ => {}
        }
    }
    match (a, b, sense) {
        (Some(p1), Some(p2), Sense::Forward) => {
            push_dedup(out, p1);
            push_dedup(out, p2);
        }
        (Some(p1), Some(p2), Sense::Reverse) => {
            push_dedup(out, p2);
            push_dedup(out, p1);
        }
        (Some(p), None, _) | (None, Some(p), _) => push_dedup(out, p),
        _ => {}
    }
}

#[inline]
fn push_dedup(out: &mut Vec<V3>, p: V3) {
    if out.last().is_none_or(|prev| (*prev - p).size() > 1e-6) {
        out.push(p);
    }
}

fn loop_points(ctx: ParseCtx<'_>, bound_id: u32) -> Vec<V3> {
    let Some(Entity::FaceBound(loop_id)) = ctx.entity(bound_id) else {
        return Vec::new();
    };
    let Some(eloop) = ctx.entity(*loop_id) else {
        return Vec::new();
    };
    match *eloop {
        Entity::VertexLoop(vid) => ctx.vert(vid).into_iter().collect(),
        Entity::EdgeLoop(span) => {
            let oe_ids = ctx.data.ref_slice(span);
            let mut out = Vec::with_capacity(oe_ids.len().saturating_mul(2));
            for &oe_id in oe_ids {
                let Some(Entity::OrientedEdge { edge, sense }) = ctx.entity(oe_id) else {
                    continue;
                };
                let s = if *sense {
                    Sense::Forward
                } else {
                    Sense::Reverse
                };
                edge_points(ctx, *edge, s, &mut out);
            }
            if out.len() >= 2
                && let (Some(first), Some(last)) = (out.first(), out.last())
                && (*first - *last).size() <= 1e-6
            {
                out.pop();
            }
            out
        }
        _ => Vec::new(),
    }
}

fn triangulate_face(skin: &mut Skin, loops: &[Vec<V3>], mesh: FaceMesh) {
    match mesh {
        FaceMesh::Cylinder | FaceMesh::Cone => {
            if push_cone_or_band(skin, loops) {
                return;
            }
        }
        FaceMesh::Sphere { center, radius } => {
            if push_cone_or_band(skin, loops) {
                return;
            }
            if loops.iter().all(|ring| ring.len() < 3) {
                push_uv_sphere(skin, center, radius);
                return;
            }
        }
        FaceMesh::Torus {
            frame,
            major,
            minor,
        } => {
            if push_cone_or_band(skin, loops) {
                return;
            }
            if loops.iter().all(|ring| ring.len() < 3) {
                push_uv_torus(skin, frame, major, minor);
                return;
            }
        }
        FaceMesh::Planar => {}
    }
    for ring in loops {
        if ring.len() < 3 {
            continue;
        }
        let base = skin.points.len();
        skin.points.extend(ring.iter().copied());
        let tris = ring.len() - 2;
        skin.faces.reserve(tris);
        skin.on.reserve(tris);
        for i in 1..(ring.len() - 1) {
            skin.faces.push([base, base + i, base + i + 1]);
            skin.on.push(0);
        }
    }
}

fn push_face(
    faces: &mut Vec<StepFace>,
    surfaces: &mut Vec<StepSurface>,
    skin: &mut Skin,
    face_id: u32,
    ctx: ParseCtx<'_>,
) {
    let Some(Entity::AdvFace(fdef)) = ctx.entity(face_id) else {
        return;
    };
    let Some(surf) = ctx.entity(fdef.surf) else {
        return;
    };
    let (face_kind, surf_kind, fallback_prefix, frame, mesh) = match *surf {
        Entity::Plane(fid) => {
            let Some(frame) = ctx.frame(fid) else { return };
            let n = if fdef.same {
                frame.axis
            } else {
                frame.axis * -1.0
            };
            (
                Some(StepFaceKind::Plane {
                    normal: [n.x, n.y, n.z],
                }),
                StepSurfaceKind::Plane {
                    normal: [n.x, n.y, n.z],
                },
                "plane",
                frame,
                FaceMesh::Planar,
            )
        }
        Entity::Cylinder {
            frame: fid,
            radius: r_raw,
        } => {
            let Some(frame) = ctx.frame(fid) else { return };
            let radius = r_raw * ctx.scale;
            let axis = [frame.axis.x, frame.axis.y, frame.axis.z];
            (
                Some(StepFaceKind::Cylinder {
                    axis,
                    radius,
                    diameter: radius * 2.0,
                }),
                StepSurfaceKind::Cylinder {
                    axis,
                    radius,
                    diameter: radius * 2.0,
                },
                "cyl",
                frame,
                FaceMesh::Cylinder,
            )
        }
        Entity::Cone {
            frame: fid,
            radius: r_raw,
            angle,
        } => {
            let Some(frame) = ctx.frame(fid) else { return };
            let radius = r_raw * ctx.scale;
            let semi_angle_rad = angle.abs() * ctx.angle_scale;
            (
                None,
                StepSurfaceKind::Cone {
                    axis: [frame.axis.x, frame.axis.y, frame.axis.z],
                    radius,
                    semi_angle_rad,
                },
                "cone",
                frame,
                FaceMesh::Cone,
            )
        }
        Entity::Sphere {
            frame: fid,
            radius: r_raw,
        } => {
            let Some(frame) = ctx.frame(fid) else { return };
            let radius = r_raw * ctx.scale;
            (
                None,
                StepSurfaceKind::Sphere { radius },
                "sphere",
                frame,
                FaceMesh::Sphere {
                    center: frame.origin,
                    radius,
                },
            )
        }
        Entity::Torus {
            frame: fid,
            major: mj,
            minor: mn,
        } => {
            let Some(frame) = ctx.frame(fid) else { return };
            let major = mj * ctx.scale;
            let minor = mn * ctx.scale;
            (
                None,
                StepSurfaceKind::Torus {
                    axis: [frame.axis.x, frame.axis.y, frame.axis.z],
                    major_radius: major,
                    minor_radius: minor,
                },
                "torus",
                frame,
                FaceMesh::Torus {
                    frame,
                    major,
                    minor,
                },
            )
        }
        _ => return,
    };
    let bound_ids = ctx.data.ref_slice(fdef.bounds);
    let mut loops = Vec::with_capacity(bound_ids.len());
    for &bid in bound_ids {
        let ring = loop_points(ctx, bid);
        if !ring.is_empty() {
            loops.push(ring);
        }
    }
    triangulate_face(skin, &loops, mesh);
    let raw_name = ctx.data.str_at(fdef.name).trim();
    let name = if raw_name.is_empty() {
        format!("{fallback_prefix}-{}", surfaces.len() + 1)
    } else {
        raw_name.to_owned()
    };
    let origin = [frame.origin.x, frame.origin.y, frame.origin.z];
    surfaces.push(StepSurface {
        name: name.clone(),
        kind: surf_kind,
        origin,
    });
    if let Some(kind) = face_kind {
        let total_pts: usize = loops.iter().map(Vec::len).sum();
        let mut all_pts = Vec::with_capacity(total_pts);
        for ring in &loops {
            for p in ring {
                all_pts.push([p.x, p.y, p.z]);
            }
        }
        faces.push(StepFace {
            name,
            kind,
            origin,
            points: all_pts,
        });
    }
}

fn bounds_of_points(points: impl Iterator<Item = V3>) -> Option<StepBounds> {
    let mut iter = points;
    let first = iter.next()?;
    let mut min = [first.x, first.y, first.z];
    let mut max = min;
    for p in iter {
        min[0] = min[0].min(p.x);
        min[1] = min[1].min(p.y);
        min[2] = min[2].min(p.z);
        max[0] = max[0].max(p.x);
        max[1] = max[1].max(p.y);
        max[2] = max[2].max(p.z);
    }
    Some(StepBounds { min, max })
}

pub fn parse_step(bytes: &[u8]) -> Result<StepRef, StepError> {
    if bytes.contains(&0u8) {
        return Err(StepError::BinaryPayload);
    }
    let text = std::str::from_utf8(bytes).map_err(|_err| StepError::InvalidUtf8)?;
    let trimmed = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (header_raw, data_sec) = split_sections(trimmed)?;
    let (schema, header) = extract_header(header_raw);
    let parsed = parse_entities(data_sec);
    let scale = detect_unit_scale_mm(&parsed);
    let angle_scale = detect_angle_scale_rad(&parsed);

    let products: Vec<String> = parsed
        .products
        .iter()
        .map(|&idx| parsed.str_at(idx).trim().to_owned())
        .collect();

    let mut solids = Vec::with_capacity(parsed.solids.len());
    let mut faces = Vec::with_capacity(parsed.adv_faces.len());
    let mut surfaces = Vec::with_capacity(parsed.adv_faces.len());
    let mut skin = Skin::default();
    let mut body_bounds = Vec::with_capacity(parsed.solids.len());

    let ctx = ParseCtx {
        data: &parsed,
        scale,
        angle_scale,
    };
    for &solid_id in &parsed.solids {
        let Some(Entity::Solid(sdef)) = parsed.entities.get(solid_id) else {
            continue;
        };
        let raw_name = parsed.str_at(sdef.name).trim();
        let sname = if raw_name.is_empty() {
            format!("solid-{}", solids.len() + 1)
        } else {
            raw_name.to_owned()
        };
        let before = skin.points.len();
        if let Some(Entity::Shell { faces: fspan, .. }) = ctx.entity(sdef.shell) {
            for &face_id in parsed.ref_slice(*fspan) {
                push_face(&mut faces, &mut surfaces, &mut skin, face_id, ctx);
            }
        }
        for &oshell_id in parsed.ref_slice(sdef.voids) {
            if let Some(Entity::OrientedShell(inner_id)) = ctx.entity(oshell_id)
                && let Some(Entity::Shell { faces: fspan, .. }) = ctx.entity(*inner_id)
            {
                for &face_id in parsed.ref_slice(*fspan) {
                    push_face(&mut faces, &mut surfaces, &mut skin, face_id, ctx);
                }
            }
        }
        if let Some(b) = bounds_of_points(skin.points.get(before..).unwrap_or(&[]).iter().copied())
        {
            body_bounds.push((sname.clone(), b));
        }
        solids.push(sname);
    }

    if surfaces.is_empty() {
        for &sid in &parsed.open_shells {
            if let Some(Entity::Shell {
                open: true,
                faces: fspan,
            }) = parsed.entities.get(sid)
            {
                for &face_id in parsed.ref_slice(*fspan) {
                    push_face(&mut faces, &mut surfaces, &mut skin, face_id, ctx);
                }
            }
        }
    }

    if surfaces.is_empty() {
        for &face_id in &parsed.adv_faces {
            if let Ok(fid) = u32::try_from(face_id) {
                push_face(&mut faces, &mut surfaces, &mut skin, fid, ctx);
            }
        }
    }

    let bounds = if !skin.points.is_empty() {
        bounds_of_points(skin.points.iter().copied())
    } else if !parsed.verts.is_empty() {
        let mut iter_min = [f64::INFINITY; 3];
        let mut iter_max = [f64::NEG_INFINITY; 3];
        let mut found = false;
        parsed.verts.for_each(|&pid| {
            if let Some(p) = ctx.point(pid) {
                found = true;
                iter_min[0] = iter_min[0].min(p.x);
                iter_min[1] = iter_min[1].min(p.y);
                iter_min[2] = iter_min[2].min(p.z);
                iter_max[0] = iter_max[0].max(p.x);
                iter_max[1] = iter_max[1].max(p.y);
                iter_max[2] = iter_max[2].max(p.z);
            }
        });
        found.then_some(StepBounds {
            min: iter_min,
            max: iter_max,
        })
    } else {
        let mut iter_min = [f64::INFINITY; 3];
        let mut iter_max = [f64::NEG_INFINITY; 3];
        let mut found = false;
        parsed.points.for_each(|&p| {
            let sp = p * scale;
            found = true;
            iter_min[0] = iter_min[0].min(sp.x);
            iter_min[1] = iter_min[1].min(sp.y);
            iter_min[2] = iter_min[2].min(sp.z);
            iter_max[0] = iter_max[0].max(sp.x);
            iter_max[1] = iter_max[1].max(sp.y);
            iter_max[2] = iter_max[2].max(sp.z);
        });
        found.then_some(StepBounds {
            min: iter_min,
            max: iter_max,
        })
    }
    .ok_or(StepError::EmptyGeometry)?;

    if body_bounds.is_empty() {
        let label = products
            .first()
            .cloned()
            .unwrap_or_else(|| "step-ref".to_owned());
        body_bounds.push((label, bounds));
    }

    Ok(StepRef {
        schema,
        header,
        unit_scale_mm: scale,
        products,
        solids,
        bounds,
        faces,
        surfaces,
        skin,
        body_bounds,
    })
}
