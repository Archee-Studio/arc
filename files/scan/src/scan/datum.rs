use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::Triangle;
use super::analyze::clean_mm;
use super::emit::fmt_mm;
use super::loft::ScanMesh;

const PLANE_COS_TOL: f64 = 0.996;
const ORTHO_DOT_TOL: f64 = 0.25;
const IDENTITY_4X4: [[f64; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DatumPlane {
    pub label: char,
    pub origin: [f64; 3],
    pub normal: [f64; 3],
    pub area_mm2: f64,
    pub flatness_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DatumFrame {
    pub primary_a: DatumPlane,
    pub secondary_b: DatumPlane,
    pub tertiary_c: DatumPlane,
    pub transform_4x4: [[f64; 4]; 4],
    pub pmi_arcl: String,
}

struct Cluster {
    n_sum: [f64; 3],
    d_sum: f64,
    origin_sum: [f64; 3],
    area: f64,
    verts: Vec<[f64; 3]>,
}

impl Cluster {
    fn unit_normal(&self) -> [f64; 3] {
        normalize3(self.n_sum)
    }

    fn offset(&self) -> f64 {
        if self.area > 1e-12 {
            self.d_sum / self.area
        } else {
            0.0
        }
    }

    fn centroid(&self) -> [f64; 3] {
        if self.area > 1e-12 {
            [
                self.origin_sum[0] / self.area,
                self.origin_sum[1] / self.area,
                self.origin_sum[2] / self.area,
            ]
        } else {
            [0.0, 0.0, 0.0]
        }
    }

    fn flatness(&self, normal: [f64; 3], origin: [f64; 3]) -> f64 {
        if self.verts.is_empty() {
            return 0.0;
        }
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for &p in &self.verts {
            let d = dot3(sub3(p, origin), normal);
            lo = lo.min(d);
            hi = hi.max(d);
        }
        if hi >= lo && lo.is_finite() && hi.is_finite() {
            hi - lo
        } else {
            0.0
        }
    }
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize3(v: [f64; 3]) -> [f64; 3] {
    let len = dot3(v, v).sqrt();
    if len > 1e-12 && len.is_finite() {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn is_finite_v3(p: [f64; 3]) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[2].is_finite()
}

fn mesh_diag_and_center(tris: &[Triangle]) -> (f64, [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for tri in tris {
        for p in tri.v {
            if !is_finite_v3(p) {
                continue;
            }
            for k in 0..3 {
                if let (Some(mn), Some(mx), Some(&val)) = (lo.get_mut(k), hi.get_mut(k), p.get(k)) {
                    *mn = mn.min(val);
                    *mx = mx.max(val);
                }
            }
        }
    }
    if !(lo[0].is_finite() && hi[0].is_finite()) {
        return (1.0, [0.0, 0.0, 0.0]);
    }
    let dx = hi[0] - lo[0];
    let dy = hi[1] - lo[1];
    let dz = hi[2] - lo[2];
    let diag = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0);
    let center = [
        0.5 * (lo[0] + hi[0]),
        0.5 * (lo[1] + hi[1]),
        0.5 * (lo[2] + hi[2]),
    ];
    (diag, center)
}

fn cluster_planes(tris: &[Triangle], offset_tol: f64) -> Vec<Cluster> {
    let mut clusters: Vec<Cluster> = Vec::new();
    for tri in tris {
        if !(is_finite_v3(tri.v[0]) && is_finite_v3(tri.v[1]) && is_finite_v3(tri.v[2])) {
            continue;
        }
        let e1 = sub3(tri.v[1], tri.v[0]);
        let e2 = sub3(tri.v[2], tri.v[0]);
        let c = cross3(e1, e2);
        let c_len = dot3(c, c).sqrt();
        let area = 0.5 * c_len;
        if area < 1e-8 || !area.is_finite() {
            continue;
        }
        let n = [c[0] / c_len, c[1] / c_len, c[2] / c_len];
        let mid = [
            (tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0,
            (tri.v[0][1] + tri.v[1][1] + tri.v[2][1]) / 3.0,
            (tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0,
        ];
        let d = dot3(n, mid);
        let mut matched: Option<(usize, f64)> = None;
        for (idx, cl) in clusters.iter().enumerate() {
            let cn = cl.unit_normal();
            let cd = cl.offset();
            let dot = dot3(n, cn);
            if dot >= PLANE_COS_TOL && (d - cd).abs() <= offset_tol {
                matched = Some((idx, 1.0));
                break;
            }
            if dot <= -PLANE_COS_TOL && (d + cd).abs() <= offset_tol {
                matched = Some((idx, -1.0));
                break;
            }
        }
        if let Some((idx, sign)) = matched {
            if let Some(cl) = clusters.get_mut(idx) {
                cl.n_sum[0] += sign * n[0] * area;
                cl.n_sum[1] += sign * n[1] * area;
                cl.n_sum[2] += sign * n[2] * area;
                cl.d_sum += sign * d * area;
                cl.origin_sum[0] += mid[0] * area;
                cl.origin_sum[1] += mid[1] * area;
                cl.origin_sum[2] += mid[2] * area;
                cl.area += area;
                cl.verts.extend_from_slice(&tri.v);
            }
        } else {
            clusters.push(Cluster {
                n_sum: [n[0] * area, n[1] * area, n[2] * area],
                d_sum: d * area,
                origin_sum: [mid[0] * area, mid[1] * area, mid[2] * area],
                area,
                verts: tri.v.to_vec(),
            });
        }
    }
    clusters.sort_by(|a, b| b.area.total_cmp(&a.area));
    clusters
}

fn orthogonal_fallback(ref_a: [f64; 3]) -> [f64; 3] {
    let seed = if ref_a[0].abs() < 0.8 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    normalize3(cross3(seed, ref_a))
}

fn build_datum_transform(
    x_axis: [f64; 3],
    y_axis: [f64; 3],
    z_axis: [f64; 3],
    c_orig: [f64; 3],
    b_orig: [f64; 3],
    a_orig: [f64; 3],
) -> [[f64; 4]; 4] {
    let tx = -dot3(x_axis, c_orig);
    let ty = -dot3(y_axis, b_orig);
    let tz = -dot3(z_axis, a_orig);
    [
        [x_axis[0], x_axis[1], x_axis[2], tx],
        [y_axis[0], y_axis[1], y_axis[2], ty],
        [z_axis[0], z_axis[1], z_axis[2], tz],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn fmt_unit(v: f64) -> String {
    let clean = if v.abs() < 1e-6 { 0.0 } else { v };
    format!("{clean:.4}")
}

fn fmt_tol(v: f64) -> String {
    let tol = if v.is_finite() && v > 0.02 {
        (v * 100.0).ceil() / 100.0
    } else {
        0.02
    };
    fmt_mm(tol)
}

fn emit_pmi_arcl(a: DatumPlane, b: DatumPlane, c: DatumPlane) -> String {
    let flat_a = fmt_tol(a.flatness_mm);
    let perp_b = fmt_tol(b.flatness_mm.max(0.05));
    let perp_c = fmt_tol(c.flatness_mm.max(0.05));
    let mut out = String::new();
    let _w = writeln!(out, "arc {}\n", arc_syntax::VERSION);
    let _w = writeln!(out, "part datum_frame {{");
    let _w = writeln!(out, "  pmi = {{");
    for (name, plane) in [("datum_a", a), ("datum_b", b), ("datum_c", c)] {
        let _w = writeln!(
            out,
            "    {name} = {{ label = \"{}\", origin = [{}, {}, {}], normal = [{}, {}, {}], flatness = {} }}",
            plane.label,
            fmt_mm(plane.origin[0]),
            fmt_mm(plane.origin[1]),
            fmt_mm(plane.origin[2]),
            fmt_unit(plane.normal[0]),
            fmt_unit(plane.normal[1]),
            fmt_unit(plane.normal[2]),
            fmt_mm(plane.flatness_mm)
        );
    }
    let _w = writeln!(out, "  }}");
    let _w = writeln!(out, "  cad = {{");
    let _w = writeln!(out, "    marks = [");
    let _w = writeln!(out, "      {{ datum = \"A\", face = \"body.bottom\" }},");
    let _w = writeln!(out, "      {{ datum = \"B\", face = \"body.front\" }},");
    let _w = writeln!(out, "      {{ datum = \"C\", face = \"body.left\" }},");
    let _w = writeln!(
        out,
        "      {{ tolerance = \"flatness\", value = {flat_a}, face = \"body.bottom\" }},"
    );
    let _w = writeln!(
        out,
        "      {{ tolerance = \"perpendicularity\", value = {perp_b}, to = \"A\", face = \"body.front\" }},"
    );
    let _w = writeln!(
        out,
        "      {{ tolerance = \"perpendicularity\", value = {perp_c}, to = [\"A\", \"B\"], face = \"body.left\" }}"
    );
    let _w = writeln!(out, "    ]");
    let _w = writeln!(out, "  }}");
    let _w = writeln!(out, "}}");
    out
}

fn clean_vec3(v: [f64; 3]) -> [f64; 3] {
    [clean_mm(v[0]), clean_mm(v[1]), clean_mm(v[2])]
}

#[must_use]
pub fn extract_datum_frame(mesh: &ScanMesh) -> DatumFrame {
    if mesh.triangles.is_empty() {
        let primary_a = DatumPlane {
            label: 'A',
            origin: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            area_mm2: 0.0,
            flatness_mm: 0.0,
        };
        let secondary_b = DatumPlane {
            label: 'B',
            origin: [0.0, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            area_mm2: 0.0,
            flatness_mm: 0.0,
        };
        let tertiary_c = DatumPlane {
            label: 'C',
            origin: [0.0, 0.0, 0.0],
            normal: [1.0, 0.0, 0.0],
            area_mm2: 0.0,
            flatness_mm: 0.0,
        };
        let pmi_arcl = emit_pmi_arcl(primary_a, secondary_b, tertiary_c);
        return DatumFrame {
            primary_a,
            secondary_b,
            tertiary_c,
            transform_4x4: IDENTITY_4X4,
            pmi_arcl,
        };
    }
    let (diag, center) = mesh_diag_and_center(&mesh.triangles);
    let offset_tol = (0.5_f64).max(0.002 * diag);
    let clusters = cluster_planes(&mesh.triangles, offset_tol);
    let Some(cl_a) = clusters.first() else {
        let empty = ScanMesh::default();
        return extract_datum_frame(&empty);
    };
    let n_a_raw = cl_a.unit_normal();
    let orig_a = cl_a.centroid();
    let area_a = cl_a.area;
    let flat_a = cl_a.flatness(n_a_raw, orig_a);
    let z_axis = n_a_raw;
    let b_pick = clusters.iter().enumerate().skip(1).find(|(_, cl)| {
        let n = cl.unit_normal();
        dot3(n, z_axis).abs() <= ORTHO_DOT_TOL
    });
    let (b_idx, n_b_raw, orig_b, area_b, flat_b) = match b_pick {
        Some((idx, cl)) => {
            let n = cl.unit_normal();
            let o = cl.centroid();
            (Some(idx), n, o, cl.area, cl.flatness(n, o))
        }
        None => (None, orthogonal_fallback(z_axis), center, 0.0, 0.0),
    };
    let proj_ba = dot3(n_b_raw, z_axis);
    let y_axis = normalize3([
        n_b_raw[0] - proj_ba * z_axis[0],
        n_b_raw[1] - proj_ba * z_axis[1],
        n_b_raw[2] - proj_ba * z_axis[2],
    ]);
    let mut x_axis = normalize3(cross3(y_axis, z_axis));
    let c_pick = clusters.iter().enumerate().skip(1).find(|(idx, cl)| {
        if Some(*idx) == b_idx {
            return false;
        }
        let n = cl.unit_normal();
        dot3(n, z_axis).abs() <= ORTHO_DOT_TOL && dot3(n, y_axis).abs() <= ORTHO_DOT_TOL
    });
    let (orig_c, area_c, flat_c) = match c_pick {
        Some((_, cl)) => {
            let n = cl.unit_normal();
            if dot3(x_axis, n) < 0.0 {
                x_axis = [-x_axis[0], -x_axis[1], -x_axis[2]];
                let y_flip = [-y_axis[0], -y_axis[1], -y_axis[2]];
                let primary_a = DatumPlane {
                    label: 'A',
                    origin: clean_vec3(orig_a),
                    normal: z_axis,
                    area_mm2: clean_mm(area_a),
                    flatness_mm: clean_mm(flat_a),
                };
                let secondary_b = DatumPlane {
                    label: 'B',
                    origin: clean_vec3(orig_b),
                    normal: y_flip,
                    area_mm2: clean_mm(area_b),
                    flatness_mm: clean_mm(flat_b),
                };
                let o = cl.centroid();
                let tertiary_c = DatumPlane {
                    label: 'C',
                    origin: clean_vec3(o),
                    normal: x_axis,
                    area_mm2: clean_mm(cl.area),
                    flatness_mm: clean_mm(cl.flatness(n, o)),
                };
                let transform_4x4 =
                    build_datum_transform(x_axis, y_flip, z_axis, o, orig_b, orig_a);
                let pmi_arcl = emit_pmi_arcl(primary_a, secondary_b, tertiary_c);
                return DatumFrame {
                    primary_a,
                    secondary_b,
                    tertiary_c,
                    transform_4x4,
                    pmi_arcl,
                };
            }
            let o = cl.centroid();
            (o, cl.area, cl.flatness(n, o))
        }
        None => (center, 0.0, 0.0),
    };
    let primary_a = DatumPlane {
        label: 'A',
        origin: clean_vec3(orig_a),
        normal: z_axis,
        area_mm2: clean_mm(area_a),
        flatness_mm: clean_mm(flat_a),
    };
    let secondary_b = DatumPlane {
        label: 'B',
        origin: clean_vec3(orig_b),
        normal: y_axis,
        area_mm2: clean_mm(area_b),
        flatness_mm: clean_mm(flat_b),
    };
    let tertiary_c = DatumPlane {
        label: 'C',
        origin: clean_vec3(orig_c),
        normal: x_axis,
        area_mm2: clean_mm(area_c),
        flatness_mm: clean_mm(flat_c),
    };
    let transform_4x4 = build_datum_transform(x_axis, y_axis, z_axis, orig_c, orig_b, orig_a);
    let pmi_arcl = emit_pmi_arcl(primary_a, secondary_b, tertiary_c);
    DatumFrame {
        primary_a,
        secondary_b,
        tertiary_c,
        transform_4x4,
        pmi_arcl,
    }
}
