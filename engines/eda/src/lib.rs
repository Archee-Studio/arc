use arc_design::Holds::Plain;
use arc_design::{Answer, Design, Engine, Fault, Finding, Node, Scale, Sign, Word, word};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use arc_circuit::ecad::kicad::{BoardSpec, KeepoutBox, MountHole};

pub const HINT: &str = "eda";
pub const ENGINE: Engine = Engine {
    name: "electronics",
    hint: HINT,
    words: WORDS,
    check,
};

pub const WORDS: &[Word] = &[
    word("traces", Plain("record"), "IPC-2152"),
    word("isolation", Plain("record"), "IEC 60664-1"),
    word("thermal", Plain("record"), "thermal"),
    word("board", Plain("record"), "board"),
    word("enclosure", Plain("record"), "enclosure"),
];

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EdaError {
    #[error("invalid EDA input for {0}: {1}")]
    InvalidInput(String, String),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceLayer {
    External,
    Internal,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopperPlane {
    #[default]
    Isolated,
    NearPlane,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceSpec {
    pub id: String,
    pub current_a: f64,
    pub width_mm: f64,
    pub copper_mm: f64,
    #[serde(default)]
    pub length_mm: Option<f64>,
    pub max_temp_rise_c: f64,
    #[serde(default)]
    pub ambient_c: Option<f64>,
    pub layer: TraceLayer,
    #[serde(default)]
    pub plane: CopperPlane,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraceReport {
    pub id: String,
    pub area_mm2: f64,
    pub max_current_a: f64,
    pub temp_rise_c: f64,
    pub resistance_ohm: f64,
    pub voltage_drop_v: f64,
    pub power_loss_w: f64,
    pub pass_current: bool,
    pub pass_temp_rise: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PollutionDegree {
    Pd1,
    Pd2,
    Pd3,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MaterialGroup {
    I,
    II,
    IIIA,
    IIIB,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InsulationClass {
    Functional,
    #[default]
    Basic,
    Reinforced,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IsolationSpec {
    pub id: String,
    pub working_vrms: f64,
    #[serde(default)]
    pub peak_v: Option<f64>,
    pub pollution: PollutionDegree,
    pub material_group: MaterialGroup,
    #[serde(default)]
    pub insulation: InsulationClass,
    pub creepage_mm: f64,
    #[serde(default)]
    pub creepage_need_mm: Option<f64>,
    pub clearance_mm: f64,
    #[serde(default)]
    pub altitude_m: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IsolationReport {
    pub id: String,
    pub required_creepage_mm: f64,
    pub required_clearance_mm: f64,
    pub altitude_factor: f64,
    pub pass_creepage: bool,
    pub pass_clearance: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThermalSpec {
    pub id: String,
    pub board_width_mm: f64,
    pub board_height_mm: f64,
    pub power_w: f64,
    #[serde(default)]
    pub copper_layers: Option<u32>,
    #[serde(default)]
    pub copper_mm: Option<f64>,
    #[serde(default)]
    pub ambient_c: Option<f64>,
    pub max_board_c: f64,
    #[serde(default)]
    pub convection_w_m2k: Option<f64>,
    pub max_flux_w_cm2: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ThermalReport {
    pub id: String,
    pub board_area_cm2: f64,
    pub flux_w_cm2: f64,
    pub thermal_resistance_k_w: f64,
    pub estimated_board_c: f64,
    pub pass_flux: bool,
    pub pass_temp: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct EnclosureSpec {
    pub inner_min_mm: [f64; 3],
    pub inner_max_mm: [f64; 3],
    pub min_clearance_mm: f64,
    pub keepout_clearance_mm: f64,
    pub obstacles: Vec<KeepoutBox>,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EnclosureReport {
    pub min_board_clearance_mm: f64,
    pub min_keepout_clearance_mm: f64,
    pub min_hole_edge_mm: f64,
    pub face_clearances_mm: [f64; 6],
    pub pass_board_clearance: bool,
    pub pass_keepout_clearance: bool,
    pub pass_hole_edges: bool,
}

#[derive(Deserialize)]
struct BoxIn {
    name: String,
    min_mm: [f64; 3],
    max_mm: [f64; 3],
}
#[derive(Deserialize)]
struct BoardIn {
    width_mm: f64,
    height_mm: f64,
    #[serde(default)]
    thickness_mm: Option<f64>,
    #[serde(default)]
    origin_mm: [f64; 2],
    #[serde(default)]
    mount_holes: Vec<[f64; 3]>,
    #[serde(default)]
    keepouts: Vec<BoxIn>,
}
#[derive(Deserialize)]
struct EncIn {
    inner_min_mm: [f64; 3],
    inner_max_mm: [f64; 3],
    min_clearance_mm: f64,
    #[serde(default)]
    keepout_clearance_mm: f64,
    #[serde(default)]
    obstacles: Vec<BoxIn>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EdaJob {
    #[serde(default)]
    traces: Vec<TraceSpec>,
    #[serde(default)]
    isolation: Vec<IsolationSpec>,
    #[serde(default)]
    thermal: Option<ThermalSpec>,
    #[serde(default)]
    board: Option<BoardIn>,
    #[serde(default)]
    enclosure: Option<EncIn>,
}

use CopperPlane as Cp;
use InsulationClass as Ic;
use MaterialGroup as Mg;
use PollutionDegree as Pd;
use TraceLayer as Tl;

const MIL_SQ: f64 = 0.0254 * 0.0254;
const IPC_B: f64 = 0.44;
const IPC_C: f64 = 0.725;
const fn ipc_k(l: Tl, p: Cp) -> f64 {
    match (l, p) {
        (Tl::External, Cp::Isolated) => 0.048,
        (Tl::External, Cp::NearPlane) => 0.048 * 1.35,
        (Tl::Internal, Cp::Isolated) => 0.024,
        (Tl::Internal, Cp::NearPlane) => 0.024 * 1.40,
    }
}

fn bad(id: &str, m: &str) -> EdaError {
    EdaError::InvalidInput(id.into(), m.into())
}
fn ck(id: &str, vs: &[f64], low: f64) -> Result<(), EdaError> {
    let ok = vs
        .iter()
        .all(|&v| v.is_finite() && (v > 0.0 || (low <= 0.0 && v >= 0.0)));
    ok.then_some(()).ok_or_else(|| bad(id, "range"))
}

pub fn trace_min_width_mm(
    i_a: f64,
    cu_mm: f64,
    dt_c: f64,
    layer: TraceLayer,
    plane: CopperPlane,
) -> Result<f64, EdaError> {
    ck("trace", &[i_a, cu_mm, dt_c], 1.0)?;
    let a = (i_a / (ipc_k(layer, plane) * dt_c.powf(IPC_B))).powf(1.0 / IPC_C);
    Ok(a * MIL_SQ / cu_mm)
}

pub fn check_trace(s: &TraceSpec) -> Result<TraceReport, EdaError> {
    let (len, amb, id) = (
        s.length_mm.unwrap_or(25.0),
        s.ambient_c.unwrap_or(25.0),
        &s.id,
    );
    ck(id, &[s.width_mm, s.copper_mm, s.max_temp_rise_c], 1.0)?;
    ck(id, &[s.current_a, len], 0.0)?;
    if !amb.is_finite() {
        return Err(bad(id, "ambient_c"));
    }
    let a = s.width_mm * s.copper_mm;
    let ac = (a / MIL_SQ).powf(IPC_C);
    let k = ipc_k(s.layer, s.plane);
    let imax = k * s.max_temp_rise_c.powf(IPC_B) * ac;
    let r = if s.current_a.abs() <= 0.0 {
        0.0
    } else {
        (s.current_a / (k * ac)).powf(1.0 / IPC_B)
    };
    let ro = 1.724e-8 * (1.0 + 0.00393 * (amb + r - 20.0)) * (len * 1e-3) / (a * 1e-6);
    let vd = s.current_a * ro;
    Ok(TraceReport {
        id: id.clone(),
        area_mm2: a,
        max_current_a: imax,
        temp_rise_c: r,
        resistance_ohm: ro,
        voltage_drop_v: vd,
        power_loss_w: s.current_a * vd,
        pass_current: s.current_a <= imax,
        pass_temp_rise: r <= s.max_temp_rise_c,
    })
}

const VOLTS: [f64; 4] = [63., 400., 800., 1000.];
const CREEP: [[f64; 4]; 4] = [
    [0.2, 1., 2.4, 3.2],
    [0.63, 2., 4., 5.],
    [0.9, 2.8, 5.6, 7.1],
    [1.25, 4., 8., 10.],
];
const CLEAR: [(f64, f64); 5] = [
    (500., 0.04),
    (1500., 0.5),
    (2500., 1.5),
    (4000., 3.),
    (6000., 5.5),
];

fn creep_base(volts: f64, row: &[f64; 4]) -> Option<f64> {
    if volts <= 63. {
        return row.first().copied();
    }
    VOLTS
        .windows(2)
        .zip(row.windows(2))
        .find_map(|(x, y)| match (x, y) {
            (&[x0, x1], &[y0, y1]) if volts <= x1 => {
                Some(y0 + (volts - x0) / (x1 - x0) * (y1 - y0))
            }
            _ => None,
        })
}

fn clear_base(peak: f64, pollution: Pd) -> Option<f64> {
    let least = match pollution {
        Pd::Pd1 => 0.04,
        Pd::Pd2 => 0.2,
        Pd::Pd3 => 0.8,
    };
    CLEAR
        .iter()
        .find(|(volts, _)| peak <= *volts)
        .map(|(_, gap)| gap.max(least))
}

fn far(id: &str, what: &str) -> EdaError {
    EdaError::InvalidInput(id.into(), what.into())
}

pub fn check_isolation(s: &IsolationSpec) -> Result<IsolationReport, EdaError> {
    let vs = [s.working_vrms, s.creepage_mm, s.clearance_mm, s.altitude_m];
    ck(&s.id, &vs, 0.0)?;
    let pk = match s.peak_v {
        Some(v) => {
            ck(&s.id, &[v], 0.0)?;
            v
        }
        None => s.working_vrms * std::f64::consts::SQRT_2,
    };
    let row = match (s.pollution, s.material_group) {
        (Pd::Pd1, _) => 0,
        (_, Mg::I) => 1,
        (_, Mg::II) => 2,
        _ => 3,
    };
    let creep = match s.creepage_need_mm {
        Some(need) => {
            ck(&s.id, &[need], 0.0)?;
            need
        }
        None if s.pollution == Pd::Pd3 => {
            return Err(far(
                &s.id,
                "creepage_need_mm is missing: Arc has no creepage table for pollution degree 3; take the value from IEC 60664-1",
            ));
        }
        None => CREEP
            .get(row)
            .and_then(|row| creep_base(s.working_vrms, row))
            .ok_or_else(|| {
                far(
                    &s.id,
                    "working_vrms is over 1000 V; take the creepage from IEC 60664-1 and give it as creepage_need_mm",
                )
            })?,
    };
    if s.altitude_m > 5000. {
        return Err(far(
            &s.id,
            "altitude_m is over 5000 m, where Arc has no factor for the clearance",
        ));
    }
    let (cm, lm) = if s.insulation == Ic::Reinforced {
        (2., 1.6)
    } else {
        (1., 1.)
    };
    let af = 1. + 0.16 * (s.altitude_m - 2000.).max(0.) / 1000.;
    let gap = clear_base(pk, s.pollution)
        .ok_or_else(|| far(&s.id, "peak_v is over 6000 V, past the clearances Arc has"))?;
    let rcl = gap * lm * af;
    let rcr = (creep * cm).max(rcl);
    Ok(IsolationReport {
        id: s.id.clone(),
        required_creepage_mm: rcr,
        required_clearance_mm: rcl,
        altitude_factor: af,
        pass_creepage: s.creepage_mm >= rcr,
        pass_clearance: s.clearance_mm >= rcl,
    })
}

pub fn check_thermal(s: &ThermalSpec) -> Result<ThermalReport, EdaError> {
    let (ly, cu) = (s.copper_layers.unwrap_or(2), s.copper_mm.unwrap_or(0.035));
    let (amb, h) = (
        s.ambient_c.unwrap_or(25.0),
        s.convection_w_m2k.unwrap_or(10.0),
    );
    ck(
        &s.id,
        &[s.board_width_mm, s.board_height_mm, cu, h, s.max_flux_w_cm2],
        1.0,
    )?;
    ck(&s.id, &[s.power_w], 0.0)?;
    if ly == 0 {
        return Err(bad(&s.id, "copper_layers"));
    }
    let acm = (s.board_width_mm * s.board_height_mm) / 100.0;
    let flx = s.power_w / acm;
    let sp = (0.70 + 0.15 * (f64::from(ly) * cu / 0.070).min(2.0)).min(1.0);
    let rth = 1.0 / (h * (2.0 * acm * 1e-4) * sp);
    let tc = amb + s.power_w * rth;
    Ok(ThermalReport {
        id: s.id.clone(),
        board_area_cm2: acm,
        flux_w_cm2: flx,
        thermal_resistance_k_w: rth,
        estimated_board_c: tc,
        pass_flux: flx <= s.max_flux_w_cm2,
        pass_temp: tc <= s.max_board_c,
    })
}

fn gap3(
    [ax0, ay0, az0]: [f64; 3],
    [ax1, ay1, az1]: [f64; 3],
    [bx0, by0, bz0]: [f64; 3],
    [bx1, by1, bz1]: [f64; 3],
) -> f64 {
    let gs = [
        (bx0 - ax1).max(ax0 - bx1),
        (by0 - ay1).max(ay0 - by1),
        (bz0 - az1).max(az0 - bz1),
    ];
    let sq: f64 = gs.iter().filter(|&&g| g > 0.0).map(|&g| g * g).sum();
    if sq > 0.0 {
        sq.sqrt()
    } else {
        gs.into_iter().fold(f64::NEG_INFINITY, f64::max)
    }
}

fn faces(b0: [f64; 3], b1: [f64; 3], e0: [f64; 3], e1: [f64; 3]) -> [f64; 6] {
    let ([x0, y0, z0], [x1, y1, z1]) = (b0, b1);
    let ([u0, v0, w0], [u1, v1, w1]) = (e0, e1);
    [x0 - u0, u1 - x1, y0 - v0, v1 - y1, z0 - w0, w1 - z1]
}

pub fn check_enclosure_clearance(
    b: &BoardSpec,
    e: &EnclosureSpec,
) -> Result<EnclosureReport, EdaError> {
    ck("board", &[b.width_mm, b.height_mm, b.thickness_mm], 1.0)?;
    ck(
        "enclosure",
        &[e.min_clearance_mm, e.keepout_clearance_mm],
        0.0,
    )?;
    let [ox, oy] = b.origin_mm;
    let (x1, y1) = (ox + b.width_mm, oy + b.height_mm);
    let fc = faces(
        [ox, oy, 0.],
        [x1, y1, b.thickness_mm],
        e.inner_min_mm,
        e.inner_max_mm,
    );
    let m6 = |v: [f64; 6]| v.into_iter().fold(f64::INFINITY, f64::min);
    let (mut mb, mut mk, mut seen) = (m6(fc), e.keepout_clearance_mm, false);
    for k in &b.keepouts {
        mb = mb.min(m6(faces(
            k.min_mm,
            k.max_mm,
            e.inner_min_mm,
            e.inner_max_mm,
        )));
        for o in &e.obstacles {
            let g = gap3(k.min_mm, k.max_mm, o.min_mm, o.max_mm);
            if !seen || g < mk {
                (mk, seen) = (g, true);
            }
        }
    }
    let mh = b
        .mount_holes
        .iter()
        .fold(b.width_mm.min(b.height_mm), |acc, h| {
            let r = h.drill_mm * 0.5;
            acc.min(
                (h.x_mm - ox - r)
                    .min(x1 - h.x_mm - r)
                    .min(h.y_mm - oy - r)
                    .min(y1 - h.y_mm - r),
            )
        });
    Ok(EnclosureReport {
        min_board_clearance_mm: mb,
        min_keepout_clearance_mm: mk,
        min_hole_edge_mm: mh,
        face_clearances_mm: fc,
        pass_board_clearance: mb >= e.min_clearance_mm,
        pass_keepout_clearance: mk >= e.keepout_clearance_mm,
        pass_hole_edges: mh >= 0.0,
    })
}

fn to_box(k: &BoxIn) -> KeepoutBox {
    KeepoutBox {
        name: k.name.clone(),
        min_mm: k.min_mm,
        max_mm: k.max_mm,
    }
}

fn pair(
    a: &mut Answer,
    p: &str,
    ns: &str,
    id: &str,
    sign: Sign,
    rs: &[(&str, f64, f64, &'static str)],
) {
    for &(k, v, l, u) in rs {
        let pass = if sign == Sign::Most { v <= l } else { v >= l };
        let c = if id.is_empty() {
            format!("{ns}.{k}")
        } else {
            format!("{ns}.{id}.{k}")
        };
        a.findings.push(Finding {
            path: p.into(),
            check: c,
            say: String::new(),
            value: v,
            sign,
            limit: l,
            unit: u,
            pass,
        });
    }
}

fn run_node(node: &Node, a: &mut Answer) -> Result<(), Fault> {
    let job: EdaJob = node.record(HINT, Scale::Millimetres)?;
    let p = &node.path;
    let f = |e: EdaError| Fault {
        path: p.clone(),
        message: e.to_string(),
        fix: "fix eda".into(),
    };
    let n0 = a.findings.len();
    let (m, g) = (Sign::Most, Sign::Least);
    for s in &job.traces {
        let r = check_trace(s).map_err(f)?;
        pair(
            a,
            p,
            "trace",
            &r.id,
            m,
            &[
                ("temp_rise", r.temp_rise_c, s.max_temp_rise_c, "C"),
                ("current", s.current_a, r.max_current_a, "A"),
            ],
        );
    }
    for s in &job.isolation {
        let r = check_isolation(s).map_err(f)?;
        pair(
            a,
            p,
            "isolation",
            &r.id,
            g,
            &[
                ("creepage", s.creepage_mm, r.required_creepage_mm, "mm"),
                ("clearance", s.clearance_mm, r.required_clearance_mm, "mm"),
            ],
        );
    }
    if let Some(s) = &job.thermal {
        let r = check_thermal(s).map_err(f)?;
        pair(
            a,
            p,
            "thermal",
            &r.id,
            m,
            &[
                ("flux", r.flux_w_cm2, s.max_flux_w_cm2, "W/cm2"),
                ("temp", r.estimated_board_c, s.max_board_c, "C"),
            ],
        );
    }
    if let (Some(b), Some(e)) = (&job.board, &job.enclosure) {
        let mh = b
            .mount_holes
            .iter()
            .map(|&[x_mm, y_mm, drill_mm]| MountHole {
                x_mm,
                y_mm,
                drill_mm,
            })
            .collect();
        let bd = BoardSpec {
            width_mm: b.width_mm,
            height_mm: b.height_mm,
            thickness_mm: b.thickness_mm.unwrap_or(1.6),
            origin_mm: b.origin_mm,
            mount_holes: mh,
            keepouts: b.keepouts.iter().map(to_box).collect(),
        };
        let ec = EnclosureSpec {
            inner_min_mm: e.inner_min_mm,
            inner_max_mm: e.inner_max_mm,
            min_clearance_mm: e.min_clearance_mm,
            keepout_clearance_mm: e.keepout_clearance_mm,
            obstacles: e.obstacles.iter().map(to_box).collect(),
        };
        let r = check_enclosure_clearance(&bd, &ec).map_err(f)?;
        pair(
            a,
            p,
            "enclosure",
            "",
            g,
            &[
                (
                    "clearance",
                    r.min_board_clearance_mm,
                    e.min_clearance_mm,
                    "mm",
                ),
                (
                    "keepout",
                    r.min_keepout_clearance_mm,
                    e.keepout_clearance_mm,
                    "mm",
                ),
            ],
        );
    }
    if a.findings.len() == n0 {
        a.skipped.push(format!("{p} has no eda checks"));
    }
    Ok(())
}

fn check(d: &Design) -> Result<Answer, Fault> {
    let mut a = Answer::default();
    for n in d.root.walk().filter(|n| n.fact(HINT).is_some()) {
        run_node(n, &mut a)?;
    }
    Ok(a)
}

#[cfg(test)]
#[path = "eda.test.rs"]
mod tests;
