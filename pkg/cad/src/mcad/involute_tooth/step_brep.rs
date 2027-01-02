use super::{
    GearGeom, InvoluteGearSpec, compute_geom, involute_pt, rotate2, usize_to_f64,
};
use crate::mcad::error::StepError;

fn involute_deriv(r_base: f64, t: f64) -> [f64; 2] {
    let (s, c) = t.sin_cos();
    [r_base * t * c, r_base * t * s]
}

fn step_real(v: f64) -> String {
    let clean = if v.abs() < 1e-12 { 0.0 } else { v };
    let text = format!("{clean:.10}");
    let trimmed = text.trim_end_matches('0');
    if trimmed == "-0." { "0.".to_owned() } else { trimmed.to_owned() }
}

struct GearStepBook {
    lines: Vec<String>,
}

struct SplineBasis<'a> {
    deg: usize,
    knots: &'a [f64],
    mults: &'a [usize],
}

impl GearStepBook {
    fn new() -> Self {
        Self { lines: Vec::new() }
    }

    fn add(&mut self, body: &str) -> usize {
        let id = self.lines.len() + 1;
        self.lines.push(format!("#{id}={body};\n"));
        id
    }

    fn pt(&mut self, x: f64, y: f64, z: f64) -> usize {
        self.add(&format!(
            "CARTESIAN_POINT('',({},{},{}))",
            step_real(x),
            step_real(y),
            step_real(z)
        ))
    }

    fn dir(&mut self, x: f64, y: f64, z: f64) -> usize {
        self.add(&format!(
            "DIRECTION('',({},{},{}))",
            step_real(x),
            step_real(y),
            step_real(z)
        ))
    }

    fn frame(&mut self, org: [f64; 3], axis: [f64; 3], ref_d: [f64; 3]) -> usize {
        let p = self.pt(org[0], org[1], org[2]);
        let a = self.dir(axis[0], axis[1], axis[2]);
        let r = self.dir(ref_d[0], ref_d[1], ref_d[2]);
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{p},#{a},#{r})"))
    }

    fn vertex(&mut self, p: [f64; 3]) -> usize {
        let pt = self.pt(p[0], p[1], p[2]);
        self.add(&format!("VERTEX_POINT('',#{pt})"))
    }

    fn refs(ids: &[usize]) -> String {
        let mut out = String::with_capacity(ids.len().saturating_mul(8));
        out.push('(');
        for (i, id) in ids.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('#');
            out.push_str(&id.to_string());
        }
        out.push(')');
        out
    }

    fn bspline_curve(&mut self, ctrl: &[[f64; 3]], knots: &[f64], mults: &[usize]) -> usize {
        let c_ids: Vec<usize> = ctrl.iter().map(|p| self.pt(p[0], p[1], p[2])).collect();
        let m_str: Vec<String> = mults.iter().map(ToString::to_string).collect();
        let k_str: Vec<String> = knots.iter().map(|&k| step_real(k)).collect();
        self.add(&format!(
            "B_SPLINE_CURVE_WITH_KNOTS('',3,{},.UNSPECIFIED.,.F.,.F.,({}),({}),.UNSPECIFIED.)",
            Self::refs(&c_ids),
            m_str.join(","),
            k_str.join(",")
        ))
    }

    fn bspline_surface(
        &mut self,
        v_rows: &[Vec<[f64; 3]>],
        u: SplineBasis<'_>,
        v: SplineBasis<'_>,
    ) -> usize {
        let u_len = v_rows.first().map_or(0, Vec::len);
        let mut row_strs = Vec::with_capacity(u_len);
        for ui in 0..u_len {
            let mut ids = Vec::with_capacity(v_rows.len());
            for row in v_rows {
                if let Some(&p) = row.get(ui) {
                    ids.push(self.pt(p[0], p[1], p[2]));
                }
            }
            row_strs.push(Self::refs(&ids));
        }
        let um: Vec<String> = u.mults.iter().map(ToString::to_string).collect();
        let uk: Vec<String> = u.knots.iter().map(|&k| step_real(k)).collect();
        let vm: Vec<String> = v.mults.iter().map(ToString::to_string).collect();
        let vk: Vec<String> = v.knots.iter().map(|&k| step_real(k)).collect();
        self.add(&format!(
            "B_SPLINE_SURFACE_WITH_KNOTS('',{},{},({}),.UNSPECIFIED.,.F.,.F.,.F.,({}),({}),({}),({}),.UNSPECIFIED.)",
            u.deg,
            v.deg,
            row_strs.join(","),
            um.join(","),
            vm.join(","),
            uk.join(","),
            vk.join(",")
        ))
    }

    fn face_from_loop(&mut self, surf: usize, edges: &[(usize, bool)], same: bool) -> usize {
        let oedges: Vec<usize> = edges
            .iter()
            .map(|&(eid, sense)| {
                let s = if sense { ".T." } else { ".F." };
                self.add(&format!("ORIENTED_EDGE('',*,*,#{eid},{s})"))
            })
            .collect();
        let lp = self.add(&format!("EDGE_LOOP('',{})", Self::refs(&oedges)));
        let bd = self.add(&format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
        let sf = if same { ".T." } else { ".F." };
        self.add(&format!("ADVANCED_FACE('',(#{bd}),#{surf},{sf})"))
    }
}

fn hermite_bezier_chain(
    pts: &[[f64; 2]],
    tans: &[[f64; 2]],
    dts: &[f64],
) -> (Vec<[f64; 2]>, Vec<f64>, Vec<usize>) {
    let spans = dts.len();
    let mut ctrl = Vec::with_capacity(spans.saturating_mul(3).saturating_add(1));
    let mut knots = Vec::with_capacity(spans.saturating_add(1));
    let mut mults = Vec::with_capacity(spans.saturating_add(1));
    if let Some(&p0) = pts.first() {
        ctrl.push(p0);
    }
    knots.push(0.0);
    mults.push(4);
    let mut acc = 0.0_f64;
    for i in 0..spans {
        let (Some(&p0), Some(&p1), Some(&d0), Some(&d1), Some(&dt)) =
            (pts.get(i), pts.get(i + 1), tans.get(i), tans.get(i + 1), dts.get(i))
        else {
            break;
        };
        let s = dt / 3.0;
        ctrl.push([p0[0] + d0[0] * s, p0[1] + d0[1] * s]);
        ctrl.push([p1[0] - d1[0] * s, p1[1] - d1[1] * s]);
        ctrl.push(p1);
        acc += dt;
        knots.push(acc);
        mults.push(if i + 1 == spans { 4 } else { 3 });
    }
    (ctrl, knots, mults)
}

enum SegKind {
    BSpline {
        ctrl: Vec<[f64; 2]>,
        knots: Vec<f64>,
        mults: Vec<usize>,
    },
    Arc {
        radius: f64,
    },
    Line,
}

struct PitchSeg {
    start: [f64; 2],
    end: [f64; 2],
    kind: SegKind,
}

fn build_pitch_segments(geom: &GearGeom, flank_samples: usize) -> Result<Vec<PitchSeg>, StepError> {
    let n = flank_samples.max(6);
    let denom = usize_to_f64(n, "flank_samples")?;
    let phi_base = -(geom.half_tooth_ang + geom.inv_alpha_t);
    let inv_start = geom.t_start - geom.t_start.atan();
    let theta_base = geom.half_tooth_ang + geom.inv_alpha_t - inv_start;
    let dt = (geom.t_tip - geom.t_start) / denom;

    let mut r_pts = Vec::with_capacity(n + 1);
    let mut r_tans = Vec::with_capacity(n + 1);
    let mut dts = Vec::with_capacity(n);
    for i in 0..=n {
        let t = geom.t_start + dt * usize_to_f64(i, "flank_idx")?;
        r_pts.push(rotate2(involute_pt(geom.r_base, t), phi_base));
        r_tans.push(rotate2(involute_deriv(geom.r_base, t), phi_base));
        if i < n {
            dts.push(dt);
        }
    }
    let (r_ctrl, r_knots, r_mults) = hermite_bezier_chain(&r_pts, &r_tans, &dts);

    let l_pts: Vec<[f64; 2]> = r_pts.iter().rev().map(|p| [p[0], -p[1]]).collect();
    let l_tans: Vec<[f64; 2]> = r_tans.iter().rev().map(|d| [-d[0], d[1]]).collect();
    let (l_ctrl, l_knots, l_mults) = hermite_bezier_chain(&l_pts, &l_tans, &dts);

    let p_r_root = [geom.r_root * (-theta_base).cos(), geom.r_root * (-theta_base).sin()];
    let p_r_start = r_pts.first().copied().unwrap_or(p_r_root);
    let p_r_tip = r_pts.last().copied().unwrap_or(p_r_root);
    let p_l_tip = l_pts.first().copied().unwrap_or(p_r_root);
    let p_l_start = l_pts.last().copied().unwrap_or(p_r_root);
    let p_l_root = [geom.r_root * theta_base.cos(), geom.r_root * theta_base.sin()];
    let p_next_root = [
        geom.r_root * (geom.pitch_ang - theta_base).cos(),
        geom.r_root * (geom.pitch_ang - theta_base).sin(),
    ];

    let mut segs = Vec::with_capacity(6);
    if geom.r_root + 1e-9 < geom.r_base {
        segs.push(PitchSeg { start: p_r_root, end: p_r_start, kind: SegKind::Line });
    }
    segs.push(PitchSeg {
        start: p_r_start,
        end: p_r_tip,
        kind: SegKind::BSpline { ctrl: r_ctrl, knots: r_knots, mults: r_mults },
    });
    segs.push(PitchSeg {
        start: p_r_tip,
        end: p_l_tip,
        kind: SegKind::Arc { radius: geom.r_tip },
    });
    segs.push(PitchSeg {
        start: p_l_tip,
        end: p_l_start,
        kind: SegKind::BSpline { ctrl: l_ctrl, knots: l_knots, mults: l_mults },
    });
    if geom.r_root + 1e-9 < geom.r_base {
        segs.push(PitchSeg { start: p_l_start, end: p_l_root, kind: SegKind::Line });
    }
    segs.push(PitchSeg {
        start: p_l_root,
        end: p_next_root,
        kind: SegKind::Arc { radius: geom.r_root },
    });
    Ok(segs)
}

fn lift_rotated(p: [f64; 2], ang: f64, z: f64) -> [f64; 3] {
    let q = rotate2(p, ang);
    [q[0], q[1], z]
}

fn emit_side_curve(
    book: &mut GearStepBook,
    p: [f64; 2],
    base_ang: f64,
    width: f64,
    delta_theta: f64,
) -> usize {
    if delta_theta.abs() < 1e-12 {
        let org = lift_rotated(p, base_ang, 0.0);
        let op = book.pt(org[0], org[1], org[2]);
        let dz = book.dir(0.0, 0.0, 1.0);
        let vec = book.add(&format!("VECTOR('',#{dz},1.)"));
        return book.add(&format!("LINE('',#{op},#{vec})"));
    }
    let samples = 6_usize;
    let mut pts = Vec::with_capacity(samples + 1);
    let mut tans = Vec::with_capacity(samples + 1);
    let mut dts = Vec::with_capacity(samples);
    let dt = 1.0 / 6.0;
    for i in 0..=samples {
        let v = dt * f64::from(u32::try_from(i).unwrap_or(0));
        let ang = base_ang + delta_theta * v;
        let q = rotate2(p, ang);
        pts.push([q[0], q[1], width * v]);
        tans.push([-q[1] * delta_theta, q[0] * delta_theta, width]);
        if i < samples {
            dts.push(dt);
        }
    }
    let mut ctrl = Vec::with_capacity(samples * 3 + 1);
    let mut knots = Vec::with_capacity(samples + 1);
    let mut mults = Vec::with_capacity(samples + 1);
    if let Some(&p0) = pts.first() {
        ctrl.push(p0);
    }
    knots.push(0.0);
    mults.push(4);
    let mut acc = 0.0_f64;
    for i in 0..samples {
        let (Some(&p0), Some(&p1), Some(&d0), Some(&d1)) =
            (pts.get(i), pts.get(i + 1), tans.get(i), tans.get(i + 1))
        else {
            break;
        };
        let s = dt / 3.0;
        ctrl.push([p0[0] + d0[0] * s, p0[1] + d0[1] * s, p0[2] + d0[2] * s]);
        ctrl.push([p1[0] - d1[0] * s, p1[1] - d1[1] * s, p1[2] - d1[2] * s]);
        ctrl.push(p1);
        acc += dt;
        knots.push(acc);
        mults.push(if i + 1 == samples { 4 } else { 3 });
    }
    book.bspline_curve(&ctrl, &knots, &mults)
}

fn emit_plan_curve(
    book: &mut GearStepBook,
    seg: &PitchSeg,
    ang: f64,
    z: f64,
    v0: usize,
    v1: usize,
) -> usize {
    let curve = match &seg.kind {
        SegKind::Line => {
            let a = lift_rotated(seg.start, ang, z);
            let b = lift_rotated(seg.end, ang, z);
            let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
            let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-12);
            let op = book.pt(a[0], a[1], a[2]);
            let dd = book.dir(dx / len, dy / len, dz / len);
            let vec = book.add(&format!("VECTOR('',#{dd},1.)"));
            book.add(&format!("LINE('',#{op},#{vec})"))
        }
        SegKind::Arc { radius } => {
            let a = lift_rotated(seg.start, ang, z);
            let r = (a[0] * a[0] + a[1] * a[1]).sqrt().max(1e-12);
            let fr = book.frame([0.0, 0.0, z], [0.0, 0.0, 1.0], [a[0] / r, a[1] / r, 0.0]);
            book.add(&format!("CIRCLE('',#{fr},{})", step_real(*radius)))
        }
        SegKind::BSpline { ctrl, knots, mults } => {
            let ctrl3: Vec<[f64; 3]> = ctrl.iter().map(|&p| lift_rotated(p, ang, z)).collect();
            book.bspline_curve(&ctrl3, knots, mults)
        }
    };
    book.add(&format!("EDGE_CURVE('',#{v0},#{v1},#{curve},.T.)"))
}

fn emit_flank_surface(
    book: &mut GearStepBook,
    ctrl: &[[f64; 2]],
    u: SplineBasis<'_>,
    base_ang: f64,
    width: f64,
    delta_theta: f64,
) -> usize {
    if delta_theta.abs() < 1e-12 {
        let rows = vec![
            ctrl.iter().map(|&p| lift_rotated(p, base_ang, 0.0)).collect(),
            ctrl.iter().map(|&p| lift_rotated(p, base_ang, width)).collect(),
        ];
        return book.bspline_surface(&rows, u, SplineBasis { deg: 1, knots: &[0.0, 1.0], mults: &[2, 2] });
    }
    let samples = 6_usize;
    let dt = 1.0 / 6.0;
    let mut rows = Vec::with_capacity(samples * 3 + 1);
    let mut v_knots = Vec::with_capacity(samples + 1);
    let mut v_mults = Vec::with_capacity(samples + 1);
    let sample_row = |v: f64| -> Vec<[f64; 3]> {
        ctrl.iter().map(|&p| lift_rotated(p, base_ang + delta_theta * v, width * v)).collect()
    };
    let deriv_row = |v: f64| -> Vec<[f64; 3]> {
        ctrl.iter()
            .map(|&p| {
                let q = rotate2(p, base_ang + delta_theta * v);
                [-q[1] * delta_theta, q[0] * delta_theta, width]
            })
            .collect()
    };
    rows.push(sample_row(0.0));
    v_knots.push(0.0);
    v_mults.push(4);
    let mut acc = 0.0_f64;
    for i in 0..samples {
        let v0 = dt * f64::from(u32::try_from(i).unwrap_or(0));
        let v1 = dt * f64::from(u32::try_from(i + 1).unwrap_or(0));
        let p0 = sample_row(v0);
        let p1 = sample_row(v1);
        let d0 = deriv_row(v0);
        let d1 = deriv_row(v1);
        let s = dt / 3.0;
        rows.push(
            p0.iter()
                .zip(&d0)
                .map(|(a, d)| [a[0] + d[0] * s, a[1] + d[1] * s, a[2] + d[2] * s])
                .collect(),
        );
        rows.push(
            p1.iter()
                .zip(&d1)
                .map(|(a, d)| [a[0] - d[0] * s, a[1] - d[1] * s, a[2] - d[2] * s])
                .collect(),
        );
        rows.push(p1);
        acc += dt;
        v_knots.push(acc);
        v_mults.push(if i + 1 == samples { 4 } else { 3 });
    }
    book.bspline_surface(&rows, u, SplineBasis { deg: 3, knots: &v_knots, mults: &v_mults })
}

pub fn emit_involute_gear_step_ap242(
    name: &str,
    spec: &InvoluteGearSpec,
) -> Result<Vec<u8>, StepError> {
    let geom = compute_geom(spec)?;
    let pitch_segs = build_pitch_segments(&geom, spec.flank_samples)?;
    let n_seg = pitch_segs.len();
    let z_usize = usize::try_from(geom.z).map_err(|_err| StepError::IntegerOverflow {
        context: "gear tooth count",
    })?;
    let total_corners = z_usize
        .checked_mul(n_seg)
        .ok_or(StepError::IntegerOverflow { context: "gear corners" })?;
    let width = spec.face_width_mm;
    let delta_theta = (width * geom.helix_rad.tan()) / geom.r_pitch;

    let mut book = GearStepBook::new();
    let app = book.add("APPLICATION_CONTEXT('managed model-based 3D engineering')");
    let _ = book.add(&format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','ap242_managed_model_based_3d_engineering',2020,#{app})"
    ));
    let pc = book.add(&format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let pdc = book.add(&format!("PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"));
    let len = book.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
    let ang = book.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    let sol = book.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    let unc = book.add(&format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-5),#{len},'distance_accuracy_value','')"
    ));
    let ctx = book.add(&format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{len},#{ang},#{sol}))REPRESENTATION_CONTEXT('',''))"
    ));
    let origin = book.frame([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let cyl_axis = book.frame([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let tip_cyl = book.add(&format!("CYLINDRICAL_SURFACE('',#{cyl_axis},{})", step_real(geom.r_tip)));
    let root_cyl = book.add(&format!("CYLINDRICAL_SURFACE('',#{cyl_axis},{})", step_real(geom.r_root)));
    let bore_cyl = book.add(&format!("CYLINDRICAL_SURFACE('',#{cyl_axis},{})", step_real(geom.r_bore)));

    let mut bot_verts = Vec::with_capacity(total_corners);
    let mut top_verts = Vec::with_capacity(total_corners);
    let mut side_edges = Vec::with_capacity(total_corners);
    for k in 0..geom.z {
        let base_ang = f64::from(k) * geom.pitch_ang;
        for seg in &pitch_segs {
            let bv = book.vertex(lift_rotated(seg.start, base_ang, 0.0));
            let tv = book.vertex(lift_rotated(seg.start, base_ang + delta_theta, width));
            let sc = emit_side_curve(&mut book, seg.start, base_ang, width, delta_theta);
            let se = book.add(&format!("EDGE_CURVE('',#{bv},#{tv},#{sc},.T.)"));
            bot_verts.push(bv);
            top_verts.push(tv);
            side_edges.push(se);
        }
    }

    let mut bot_edges = Vec::with_capacity(total_corners);
    let mut top_edges = Vec::with_capacity(total_corners);
    let mut faces = Vec::with_capacity(total_corners + 3);
    for k in 0..z_usize {
        let base_ang = f64::from(u32::try_from(k).unwrap_or(0)) * geom.pitch_ang;
        for si in 0..n_seg {
            let idx = k * n_seg + si;
            let next = (idx + 1) % total_corners;
            let Some(seg) = pitch_segs.get(si) else { continue };
            let (Some(&bv0), Some(&bv1), Some(&tv0), Some(&tv1), Some(&se0), Some(&se1)) = (
                bot_verts.get(idx),
                bot_verts.get(next),
                top_verts.get(idx),
                top_verts.get(next),
                side_edges.get(idx),
                side_edges.get(next),
            ) else {
                continue;
            };
            let be = emit_plan_curve(&mut book, seg, base_ang, 0.0, bv0, bv1);
            let te = emit_plan_curve(&mut book, seg, base_ang + delta_theta, width, tv0, tv1);
            bot_edges.push(be);
            top_edges.push(te);
            let surf = match &seg.kind {
                SegKind::Arc { radius } => {
                    if (*radius - geom.r_tip).abs() < 1e-9 { tip_cyl } else { root_cyl }
                }
                SegKind::BSpline { ctrl, knots, mults } => {
                    emit_flank_surface(&mut book, ctrl, SplineBasis { deg: 3, knots, mults }, base_ang, width, delta_theta)
                }
                SegKind::Line => {
                    emit_flank_surface(&mut book, &[seg.start, seg.end], SplineBasis { deg: 1, knots: &[0.0, 1.0], mults: &[2, 2] }, base_ang, width, delta_theta)
                }
            };
            let face_edges = [(be, true), (se1, true), (te, false), (se0, false)];
            faces.push(book.face_from_loop(surf, &face_edges, true));
        }
    }

    let b_bot_v = book.vertex([geom.r_bore, 0.0, 0.0]);
    let b_top_v = book.vertex([geom.r_bore, 0.0, width]);
    let b_bot_fr = book.frame([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let b_top_fr = book.frame([0.0, 0.0, width], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let b_bot_c = book.add(&format!("CIRCLE('',#{b_bot_fr},{})", step_real(geom.r_bore)));
    let b_top_c = book.add(&format!("CIRCLE('',#{b_top_fr},{})", step_real(geom.r_bore)));
    let b_bot_e = book.add(&format!("EDGE_CURVE('',#{b_bot_v},#{b_bot_v},#{b_bot_c},.T.)"));
    let b_top_e = book.add(&format!("EDGE_CURVE('',#{b_top_v},#{b_top_v},#{b_top_c},.T.)"));
    let b_sp = book.pt(geom.r_bore, 0.0, 0.0);
    let b_sd = book.dir(0.0, 0.0, 1.0);
    let b_sv = book.add(&format!("VECTOR('',#{b_sd},1.)"));
    let b_sl = book.add(&format!("LINE('',#{b_sp},#{b_sv})"));
    let b_se = book.add(&format!("EDGE_CURVE('',#{b_bot_v},#{b_top_v},#{b_sl},.T.)"));
    faces.push(book.face_from_loop(
        bore_cyl,
        &[(b_bot_e, false), (b_se, true), (b_top_e, true), (b_se, false)],
        false,
    ));

    let bot_pl_fr = book.frame([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let bot_pl = book.add(&format!("PLANE('',#{bot_pl_fr})"));
    let bot_outer_oedges: Vec<usize> = bot_edges
        .iter()
        .rev()
        .map(|&eid| book.add(&format!("ORIENTED_EDGE('',*,*,#{eid},.F.)")))
        .collect();
    let bot_outer_lp = book.add(&format!("EDGE_LOOP('',{})", GearStepBook::refs(&bot_outer_oedges)));
    let bot_outer_bd = book.add(&format!("FACE_OUTER_BOUND('',#{bot_outer_lp},.T.)"));
    let bot_inner_oe = book.add(&format!("ORIENTED_EDGE('',*,*,#{b_bot_e},.T.)"));
    let bot_inner_lp = book.add(&format!("EDGE_LOOP('',(#{bot_inner_oe}))"));
    let bot_inner_bd = book.add(&format!("FACE_BOUND('',#{bot_inner_lp},.T.)"));
    faces.push(book.add(&format!("ADVANCED_FACE('',(#{bot_outer_bd},#{bot_inner_bd}),#{bot_pl},.F.)")));

    let top_pl_fr = book.frame([0.0, 0.0, width], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let top_pl = book.add(&format!("PLANE('',#{top_pl_fr})"));
    let top_outer_oedges: Vec<usize> = top_edges
        .iter()
        .map(|&eid| book.add(&format!("ORIENTED_EDGE('',*,*,#{eid},.T.)")))
        .collect();
    let top_outer_lp = book.add(&format!("EDGE_LOOP('',{})", GearStepBook::refs(&top_outer_oedges)));
    let top_outer_bd = book.add(&format!("FACE_OUTER_BOUND('',#{top_outer_lp},.T.)"));
    let top_inner_oe = book.add(&format!("ORIENTED_EDGE('',*,*,#{b_top_e},.F.)"));
    let top_inner_lp = book.add(&format!("EDGE_LOOP('',(#{top_inner_oe}))"));
    let top_inner_bd = book.add(&format!("FACE_BOUND('',#{top_inner_lp},.T.)"));
    faces.push(book.add(&format!("ADVANCED_FACE('',(#{top_outer_bd},#{top_inner_bd}),#{top_pl},.T.)")));

    let esc = name.replace('\'', "''");
    let shell = book.add(&format!("CLOSED_SHELL('',{})", GearStepBook::refs(&faces)));
    let solid = book.add(&format!("MANIFOLD_SOLID_BREP('{esc}',#{shell})"));
    let rep = book.add(&format!(
        "ADVANCED_BREP_SHAPE_REPRESENTATION('{esc}',(#{origin},#{solid}),#{ctx})"
    ));
    let prod = book.add(&format!("PRODUCT('{esc}','{esc}','',(#{pc}))"));
    let _ = book.add(&format!("PRODUCT_RELATED_PRODUCT_CATEGORY('part','',(#{prod}))"));
    let pdf = book.add(&format!("PRODUCT_DEFINITION_FORMATION('','',#{prod})"));
    let pd = book.add(&format!("PRODUCT_DEFINITION('design','',#{pdf},#{pdc})"));
    let pds = book.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
    let _ = book.add(&format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})"));

    Ok(format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('{esc}'),'2;1');\nFILE_NAME('{esc}.step','2026-01-01T00:00:00',('arc'),('arc'),'arc','arc','');\nFILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF {{ 1 0 10303 442 1 1 4 }}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
        book.lines.concat()
    )
    .into_bytes())
}
