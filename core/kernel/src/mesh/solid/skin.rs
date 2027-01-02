use std::f64::consts::TAU;

use crate::solid::{Edge, Leaf, Outline, Point, Pose, Shape, V3};
use earcut::Earcut;

use crate::mesh::solid::surface::Surface;

#[derive(Clone, Copy, Debug)]
pub struct Detail {
    pub sag: f64,
    pub fair: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skin {
    pub points: Vec<V3>,
    pub faces: Vec<[usize; 3]>,
    pub on: Vec<usize>,
    pub surfaces: Vec<Surface>,
}

struct Rim {
    points: Vec<Point>,
    edges: Vec<usize>,
}

pub(crate) fn area(points: &[Point]) -> f64 {
    let next = points.iter().cycle().skip(1);
    let sum = points.iter().zip(next);
    sum.map(|(a, b)| a.0.mul_add(b.1, -(b.0 * a.1)))
        .sum::<f64>()
        / 2.0
}

pub(crate) fn steps(radius: f64, sweep: f64, sag: f64, least: i32) -> i32 {
    let step = 2.0 * (1.0 - (sag / radius.max(sag)).min(0.5)).acos();
    let mut count = least;
    while sweep.abs() / f64::from(count) > step && count < 720 {
        count += least;
    }
    count
}

fn arc(edge: &Edge, sag: f64) -> Vec<Point> {
    let Some(round) = edge.round() else {
        return vec![edge.a];
    };
    let grid = TAU / f64::from(steps(round.radius, TAU, sag, 8));
    let turn = round.sweep.signum();
    let first = round.from * turn / grid;
    let last = first + round.sweep.abs() / grid;
    let mut stop = (first + 1e-6).floor() + 1.0;
    let mut out = vec![edge.a];
    while stop < last - 1e-6 {
        let (sin, cos) = (stop * grid * turn).sin_cos();
        out.push((
            round.radius.mul_add(cos, round.center.0),
            round.radius.mul_add(sin, round.center.1),
        ));
        stop += 1.0;
    }
    out
}

fn rim(outline: &Outline, sag: f64) -> Rim {
    let mut points: Vec<Point> = Vec::new();
    let mut edges = Vec::new();
    for (index, edge) in outline.edges().enumerate() {
        let dx = edge.b.0 - edge.a.0;
        let dy = edge.b.1 - edge.a.1;
        if dx.mul_add(dx, dy * dy) < 1e-18 {
            continue;
        }
        for point in arc(&edge, sag) {
            points.push(point);
            edges.push(index);
        }
    }
    if area(&points) < 0.0 && !edges.is_empty() {
        points.reverse();
        edges.reverse();
        edges.rotate_left(1);
    }
    Rim { points, edges }
}

#[must_use]
pub fn earcut_polygon(coords: &[[f64; 2]], hole_indices: &[usize]) -> Vec<usize> {
    let mut found = Vec::new();
    Earcut::new().earcut_slice(coords, hole_indices, &mut found);
    found
}

pub(crate) fn caps(points: &[Point]) -> Vec<[usize; 3]> {
    let flat: Vec<[f64; 2]> = points.iter().map(|p| [p.0, p.1]).collect();
    let mut found: Vec<usize> = Vec::new();
    Earcut::new().earcut_slice(&flat, &[], &mut found);
    let corner = |index: usize| points.get(index).copied().unwrap_or_default();
    found
        .chunks(3)
        .filter_map(|three| match *three {
            [a, b, c] if area(&[corner(a), corner(b), corner(c)]) > 0.0 => Some([a, b, c]),
            [a, b, c] => Some([a, c, b]),
            _ => None,
        })
        .collect()
}

impl Skin {
    pub(crate) fn add(&mut self, p: V3) -> usize {
        self.points.push(p);
        self.points.len() - 1
    }

    pub(crate) fn face(&mut self, face: [usize; 3], on: usize) {
        let [a, b, c] = face;
        if a != b && b != c && c != a {
            self.faces.push(face);
            self.on.push(on);
        }
    }

    pub(crate) fn surface(&mut self, surface: Surface) -> usize {
        self.surfaces.push(surface);
        self.surfaces.len() - 1
    }
}

fn pushed(outline: &Outline, length: f64, pose: &Pose, detail: Detail) -> Skin {
    let mut out = Skin::default();
    let rim = rim(outline, detail.sag);
    for edge in outline.edges() {
        out.surface(Surface::pushed(&edge, pose));
    }
    let ends = [0.0, length].map(|x| {
        let on = out.surface(Surface::Plane {
            at: pose.apply(V3::X * x),
            normal: pose.x,
        });
        let ring: Vec<usize> = rim
            .points
            .iter()
            .map(|p| out.add(pose.apply(V3::new(x, p.0, p.1))))
            .collect();
        (ring, on)
    });
    let [(low, bottom), (high, top)] = ends;
    let sides = low.iter().zip(&high);
    let next = sides.clone().cycle().skip(1);
    for (((a, up), (b, over)), on) in sides.zip(next).zip(&rim.edges) {
        out.face([*a, *b, *over], *on);
        out.face([*a, *over, *up], *on);
    }
    for [a, b, c] in caps(&rim.points) {
        let pick = |ring: &[usize], index: usize| ring.get(index).copied().unwrap_or(0);
        out.face([pick(&low, a), pick(&low, c), pick(&low, b)], bottom);
        out.face([pick(&high, a), pick(&high, b), pick(&high, c)], top);
    }
    out
}

fn turned((outline, sweep): (&Outline, f64), pose: &Pose, reach: f64, detail: Detail) -> Skin {
    let mut out = Skin::default();
    let rim = rim(outline, detail.sag);
    for edge in outline.edges() {
        out.surface(Surface::turned(&edge, pose));
    }
    let whole = sweep >= TAU - 1e-12;
    let count = steps(reach, sweep, detail.sag, if whole { 24 } else { 2 });
    let step = sweep / f64::from(count);
    let swell = if detail.fair && step.abs() >= 1e-9 {
        (step / step.sin()).sqrt()
    } else {
        1.0
    };
    let rings = if whole { count } else { count + 1 };
    let mut grid: Vec<Vec<usize>> = Vec::new();
    let mut hub: Vec<Option<usize>> = vec![None; rim.points.len()];
    for index in 0..rings {
        let (sin, cos) = (step * f64::from(index)).sin_cos();
        let mut ring = Vec::new();
        for ((x, r), hub) in rim.points.iter().zip(&mut hub) {
            if *r < 1e-9 {
                ring.push(*hub.get_or_insert_with(|| out.add(pose.apply(V3::X * *x))));
            } else {
                let r = r * swell;
                ring.push(out.add(pose.apply(V3::new(*x, r * cos, r * sin))));
            }
        }
        grid.push(ring);
    }
    let pairs = grid.iter().zip(grid.iter().cycle().skip(1));
    let spans = if whole { grid.len() } else { grid.len() - 1 };
    let after = rim.points.iter().cycle().skip(1);
    let ends = rim.points.iter().zip(after);
    let lows: Vec<bool> = ends
        .map(|(a, b)| {
            if (a.0 - b.0).abs() > 1e-9 {
                a.0 < b.0
            } else {
                a.1 < b.1
            }
        })
        .collect();
    for (here, there) in pairs.take(spans) {
        let sides = here.iter().zip(there);
        let next = sides.clone().cycle().skip(1);
        for ((((a, up), (b, over)), on), low) in sides.zip(next).zip(&rim.edges).zip(&lows) {
            if a == up && b == over {
                continue;
            }
            if *low {
                out.face([*a, *b, *over], *on);
                out.face([*a, *over, *up], *on);
            } else {
                out.face([*a, *b, *up], *on);
                out.face([*b, *over, *up], *on);
            }
        }
    }
    if !whole && let (Some(first), Some(last)) = (grid.first(), grid.last()) {
        let ends = [(0.0, first, true), (sweep, last, false)].map(|(angle, ring, back)| {
            let (sin, cos) = angle.sin_cos();
            let normal = pose.turn(V3::new(0.0, -sin, cos));
            let on = out.surface(Surface::Plane {
                at: pose.at,
                normal,
            });
            (ring, on, back)
        });
        for three in caps(&rim.points) {
            let [a, b, c] = three;
            for (ring, on, back) in ends {
                let pick = |index: usize| ring.get(index).copied().unwrap_or(0);
                out.face(
                    if back {
                        [pick(a), pick(c), pick(b)]
                    } else {
                        [pick(a), pick(b), pick(c)]
                    },
                    on,
                );
            }
        }
    }
    out
}

fn meshed(shape: &Shape, pose: &Pose, sag: f64) -> Skin {
    use std::collections::HashMap;

    let Some((raw_pts, raw_faces, _)) = shape.skin_mesh(sag) else {
        return Skin::default();
    };
    let points: Vec<V3> = raw_pts.iter().map(|p| pose.apply(*p)).collect();
    let mut surfaces: Vec<Surface> = Vec::new();
    let mut plane_map: HashMap<[i64; 4], usize> = HashMap::new();
    let mut faces = Vec::with_capacity(raw_faces.len());
    let mut on = Vec::with_capacity(raw_faces.len());
    let quant = |v: f64, scale: f64| {
        if v.is_finite() {
            format!("{:.0}", (v * scale).round())
                .parse::<i64>()
                .unwrap_or(0)
        } else {
            0
        }
    };
    for f in raw_faces {
        let (Some(&a), Some(&b), Some(&c)) =
            (points.get(f[0]), points.get(f[1]), points.get(f[2]))
        else {
            continue;
        };
        let raw_n = (b - a).cross(c - a);
        let len = raw_n.size();
        if len < 1e-18 {
            continue;
        }
        let mut n = raw_n * (1.0 / len);
        let d = n.dot(a);
        let flip = if n.x.abs() > 1e-6 {
            n.x < 0.0
        } else if n.y.abs() > 1e-6 {
            n.y < 0.0
        } else {
            n.z < 0.0
        };
        if flip {
            n = -n;
        }
        let d = if flip { -d } else { d };
        let key = [
            quant(n.x, 1e5),
            quant(n.y, 1e5),
            quant(n.z, 1e5),
            quant(d, 1e4),
        ];
        let surf = if let Some(&known) = plane_map.get(&key) {
            known
        } else {
            let idx = surfaces.len();
            surfaces.push(Surface::Plane { at: a, normal: n });
            let _ = plane_map.insert(key, idx);
            idx
        };
        faces.push(f);
        on.push(surf);
    }
    Skin {
        points,
        faces,
        on,
        surfaces,
    }
}

#[must_use]
pub fn skin(leaf: &Leaf, reach: f64, detail: Detail) -> Skin {
    match &leaf.shape {
        Shape::Extrude { outline, length } => pushed(outline, *length, &leaf.pose, detail),
        Shape::Turn { outline, sweep } => turned((outline, *sweep), &leaf.pose, reach, detail),
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => {
            meshed(&leaf.shape, &leaf.pose, detail.sag)
        }
    }
}

pub fn shell_skin(skin: &Skin, thickness: f64, open_surfaces: &[usize]) -> Result<Skin, String> {
    use std::collections::BTreeMap;

    use crate::geom::{SolidTriSurface, TopoId, Vec3, shell_solid};

    let positions: Vec<Vec3> = skin.points.iter().map(|p| Vec3::new(p.x, p.y, p.z)).collect();
    let mut triangles: Vec<[u32; 3]> = Vec::with_capacity(skin.faces.len());
    let mut face_topos: Vec<TopoId> = Vec::with_capacity(skin.faces.len());
    let mut surf_to_topo: BTreeMap<usize, TopoId> = BTreeMap::new();
    let mut topo_to_surf: BTreeMap<TopoId, usize> = BTreeMap::new();

    for (face, &surf) in skin.faces.iter().zip(&skin.on) {
        let mut tri = [0_u32; 3];
        for (slot, &idx) in tri.iter_mut().zip(face) {
            *slot = u32::try_from(idx).map_err(|e| format!("vertex index overflow: {e}"))?;
        }
        let topo = if let Some(&known) = surf_to_topo.get(&surf) {
            known
        } else {
            let derived = TopoId::derive("skin.shell", "surface", &format!("{surf}"))
                .map_err(|e| e.to_string())?;
            let _ = surf_to_topo.insert(surf, derived);
            let _ = topo_to_surf.insert(derived, surf);
            derived
        };
        triangles.push(tri);
        face_topos.push(topo);
    }

    let open_topos: Vec<TopoId> = open_surfaces
        .iter()
        .filter_map(|surf| surf_to_topo.get(surf).copied())
        .collect();
    let solid = SolidTriSurface::build(positions, triangles, face_topos)
        .map_err(|e| e.to_string())?;
    let shelled = shell_solid("skin.shell", &solid, thickness, &open_topos)
        .map_err(|e| e.to_string())?;

    let points: Vec<V3> = shelled.positions.iter().map(|p| V3::new(p.x, p.y, p.z)).collect();
    let mut faces: Vec<[usize; 3]> = Vec::with_capacity(shelled.triangles.len());
    let mut on: Vec<usize> = Vec::with_capacity(shelled.triangles.len());
    for (tri, topo) in shelled.triangles.iter().zip(&shelled.face_topos) {
        let mut f = [0_usize; 3];
        for (slot, &idx) in f.iter_mut().zip(tri) {
            *slot = usize::try_from(idx).map_err(|e| format!("vertex index overflow: {e}"))?;
        }
        faces.push(f);
        on.push(topo_to_surf.get(topo).copied().unwrap_or(0));
    }

    Ok(Skin {
        points,
        faces,
        on,
        surfaces: skin.surfaces.clone(),
    })
}
