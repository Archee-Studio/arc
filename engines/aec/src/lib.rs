use std::error::Error;
use std::fmt;

use arc_design::Holds::{One, Plain, Record};
use arc_design::{Answer, Design, Engine, Fault, Finding, Node, Scale, Sign, Word, word};
use serde::{Deserialize, Serialize};

const HINT: &str = "aec";

pub const DEFAULT_EXIT_WIDTH_PER_PERSON_MM: f64 = 5.0;
pub const DRIFT_LIMIT_SEISMIC: f64 = 0.020;
pub const DRIFT_LIMIT_WIND: f64 = 0.0025;
pub const DEFLECTION_RATIO_LIVE_FLOOR: f64 = 360.0;
pub const DEFLECTION_RATIO_TOTAL_FLOOR: f64 = 240.0;
pub const DEFLECTION_RATIO_ROOF: f64 = 180.0;

const LOAD_WORDS: &[Word] = &[
    word("dead_kn", Plain("number"), "dead load kN"),
    word("live_kn", Plain("number"), "live load kN"),
    word("wind_kn", Plain("number"), "wind load kN"),
    word("seismic_kn", Plain("number"), "seismic load kN"),
    word("capacity_kn", Plain("number"), "capacity kN"),
    word("standard", One(&["asce7_lrfd", "eurocode0"]), "load code"),
];
const DEFL_WORDS: &[Word] = &[
    word("id", Plain("text"), "member id"),
    word("span_m", Plain("length"), "span"),
    word("deflection_m", Plain("length"), "deflection"),
    word(
        "service",
        One(&["live_floor", "total_floor", "roof"]),
        "service",
    ),
];
const DRIFT_WORDS: &[Word] = &[
    word("story", Plain("text"), "story"),
    word("drift_m", Plain("length"), "drift"),
    word("story_height_m", Plain("length"), "height"),
    word("load_kind", One(&["seismic", "wind"]), "lateral kind"),
];
const EGRESS_WORDS: &[Word] = &[
    word("space", Plain("text"), "space"),
    word("area_m2", Plain("number"), "area m2"),
    word("load_factor_m2", Plain("number"), "load factor m2"),
    word("provided_exit_width_m", Plain("length"), "exit width"),
    word("provided_exits", Plain("number"), "exit count"),
    word(
        "width_per_person_mm",
        Plain("number"),
        "width per person mm",
    ),
];
const DATUM_POINT_WORDS: &[Word] = &[
    word("name", Plain("text"), "point name"),
    word("declared_elevation_m", Plain("number"), "declared m"),
    word("datum_offset_m", Plain("number"), "offset m"),
    word("surveyed_elevation_m", Plain("number"), "surveyed m"),
];
const DATUM_WORDS: &[Word] = &[
    word("reference_datum_m", Plain("number"), "reference m"),
    word("tolerance_m", Plain("number"), "tolerance m"),
    word("points", Record(DATUM_POINT_WORDS), "datum points"),
];
pub const WORDS: &[Word] = &[
    word("loads", Record(LOAD_WORDS), "LRFD load demand"),
    word(
        "deflections",
        Record(DEFL_WORDS),
        "L/360 L/240 L/180 checks",
    ),
    word("drifts", Record(DRIFT_WORDS), "lateral story drift checks"),
    word(
        "egress",
        Record(EGRESS_WORDS),
        "occupancy and egress checks",
    ),
    word("datums", Record(DATUM_WORDS), "site datum audit"),
];

pub const ENGINE: Engine = Engine {
    name: "aec",
    hint: HINT,
    words: WORDS,
    check,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AecError {
    NonFinite(&'static str),
    InvalidInput(String),
}

impl fmt::Display for AecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite(field) => write!(f, "aec field `{field}` must be finite"),
            Self::InvalidInput(msg) => write!(f, "aec invalid input: {msg}"),
        }
    }
}

impl Error for AecError {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadStandard {
    #[default]
    Asce7Lrfd,
    Eurocode0,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoadDemand {
    pub dead_kn: f64,
    pub live_kn: f64,
    pub wind_kn: f64,
    pub seismic_kn: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LoadComboResult {
    pub label: &'static str,
    pub factored_kn: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LoadEnvelope {
    pub standard: LoadStandard,
    pub combos: Vec<LoadComboResult>,
    pub governing_label: &'static str,
    pub governing_kn: f64,
    pub uplift_label: &'static str,
    pub uplift_kn: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberService {
    LiveFloor,
    TotalFloor,
    Roof,
}

impl MemberService {
    #[must_use]
    pub const fn span_ratio(self) -> f64 {
        match self {
            Self::LiveFloor => DEFLECTION_RATIO_LIVE_FLOOR,
            Self::TotalFloor => DEFLECTION_RATIO_TOTAL_FLOOR,
            Self::Roof => DEFLECTION_RATIO_ROOF,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LiveFloor => "L/360",
            Self::TotalFloor => "L/240",
            Self::Roof => "L/180",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeflectionCheckInput {
    pub span_mm: f64,
    pub deflection_mm: f64,
    pub service: MemberService,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DeflectionResult {
    pub service: MemberService,
    pub span_mm: f64,
    pub deflection_mm: f64,
    pub limit_mm: f64,
    pub ratio_limit: f64,
    pub actual_span_ratio: f64,
    pub utilization: f64,
    pub pass: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LateralLoadKind {
    Seismic,
    Wind,
}

impl LateralLoadKind {
    #[must_use]
    pub const fn limit_ratio(self) -> f64 {
        match self {
            Self::Seismic => DRIFT_LIMIT_SEISMIC,
            Self::Wind => DRIFT_LIMIT_WIND,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Seismic => "seismic",
            Self::Wind => "wind",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DriftCheckInput {
    pub story: String,
    pub drift_mm: f64,
    pub story_height_mm: f64,
    pub load_kind: LateralLoadKind,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DriftResult {
    pub story: String,
    pub load_kind: LateralLoadKind,
    pub drift_mm: f64,
    pub story_height_mm: f64,
    pub ratio: f64,
    pub limit_ratio: f64,
    pub utilization: f64,
    pub pass: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EgressInput {
    pub space: String,
    pub area_m2: f64,
    pub load_factor_m2: f64,
    pub provided_exit_width_mm: f64,
    pub provided_exits: u32,
    pub width_per_person_mm: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EgressResult {
    pub space: String,
    pub occupant_load: u32,
    pub required_exits: u32,
    pub provided_exits: u32,
    pub required_exit_width_mm: f64,
    pub provided_exit_width_mm: f64,
    pub width_pass: bool,
    pub exits_pass: bool,
    pub pass: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DatumPoint {
    pub name: String,
    pub declared_elevation_m: f64,
    pub datum_offset_m: f64,
    pub surveyed_elevation_m: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DatumMismatch {
    pub name: String,
    pub expected_m: f64,
    pub actual_m: f64,
    pub deviation_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DatumCheckResult {
    pub reference_datum_m: f64,
    pub max_deviation_m: f64,
    pub tolerance_m: f64,
    pub mismatches: Vec<DatumMismatch>,
    pub pass: bool,
}

fn fin(value: f64, field: &'static str) -> Result<f64, AecError> {
    value
        .is_finite()
        .then_some(value)
        .ok_or(AecError::NonFinite(field))
}

fn check_egress_err() -> AecError {
    bad("invalid egress input")
}

fn combo_terms(standard: LoadStandard) -> [(&'static str, f64, f64, f64, f64); 5] {
    match standard {
        LoadStandard::Asce7Lrfd => [
            ("1.4D", 1.4, 0.0, 0.0, 0.0),
            ("1.2D + 1.6L", 1.2, 1.6, 0.0, 0.0),
            ("1.2D + 1.0L + 1.0W", 1.2, 1.0, 1.0, 0.0),
            ("1.2D + 1.0L + 1.0E", 1.2, 1.0, 0.0, 1.0),
            ("0.9D + 1.0W", 0.9, 0.0, 1.0, 0.0),
        ],
        LoadStandard::Eurocode0 => [
            ("1.35D", 1.35, 0.0, 0.0, 0.0),
            ("1.35D + 1.5L", 1.35, 1.5, 0.0, 0.0),
            ("1.35D + 1.05L + 1.5W", 1.35, 1.05, 1.5, 0.0),
            ("1.0D + 0.3L + 1.0E", 1.0, 0.3, 0.0, 1.0),
            ("0.9D + 1.5W", 0.9, 0.0, 1.5, 0.0),
        ],
    }
}

pub fn evaluate_load_combinations(
    demand: &LoadDemand,
    standard: LoadStandard,
) -> Result<LoadEnvelope, AecError> {
    let (d, l, w, e) = (
        fin(demand.dead_kn, "dead_kn")?,
        fin(demand.live_kn, "live_kn")?,
        fin(demand.wind_kn, "wind_kn")?,
        fin(demand.seismic_kn, "seismic_kn")?,
    );
    let combos: Vec<LoadComboResult> = combo_terms(standard)
        .into_iter()
        .map(|(label, fd, fl, fw, fe)| LoadComboResult {
            label,
            factored_kn: fd * d + fl * l + fw * w + fe * e,
        })
        .collect();
    let mut gov = combos.first().ok_or_else(|| bad("no load combos"))?;
    let mut upl = gov;
    for c in &combos {
        if c.factored_kn > gov.factored_kn {
            gov = c;
        }
        if c.factored_kn < upl.factored_kn {
            upl = c;
        }
    }
    Ok(LoadEnvelope {
        standard,
        governing_label: gov.label,
        governing_kn: gov.factored_kn,
        uplift_label: upl.label,
        uplift_kn: upl.factored_kn,
        combos,
    })
}

fn bad(msg: &str) -> AecError {
    AecError::InvalidInput(msg.to_owned())
}

pub fn check_deflection(input: &DeflectionCheckInput) -> Result<DeflectionResult, AecError> {
    let s = fin(input.span_mm, "span_mm")?;
    let d = fin(input.deflection_mm, "deflection_mm")?.abs();
    if s <= 0.0 {
        return Err(bad("span_mm must be > 0"));
    }
    let rl = input.service.span_ratio();
    let lim = s / rl;
    let ar = if d > 0.0 { s / d } else { f64::INFINITY };
    Ok(DeflectionResult {
        service: input.service,
        span_mm: s,
        deflection_mm: d,
        limit_mm: lim,
        ratio_limit: rl,
        actual_span_ratio: ar,
        utilization: d / lim,
        pass: d <= lim,
    })
}

pub fn check_story_drift(input: &DriftCheckInput) -> Result<DriftResult, AecError> {
    let d = fin(input.drift_mm, "drift_mm")?.abs();
    let h = fin(input.story_height_mm, "story_height_mm")?;
    if h <= 0.0 {
        return Err(bad("story_height_mm must be > 0"));
    }
    let lim = input.load_kind.limit_ratio();
    let ratio = d / h;
    Ok(DriftResult {
        story: input.story.clone(),
        load_kind: input.load_kind,
        drift_mm: d,
        story_height_mm: h,
        ratio,
        limit_ratio: lim,
        utilization: ratio / lim,
        pass: ratio <= lim,
    })
}

fn required_exits_for(n: u32) -> u32 {
    if n >= 1000 {
        4
    } else if n >= 501 {
        3
    } else if n >= 50 {
        2
    } else {
        1
    }
}

pub fn check_egress(input: &EgressInput) -> Result<EgressResult, AecError> {
    let a = fin(input.area_m2, "area_m2")?;
    let lf = fin(input.load_factor_m2, "load_factor_m2")?;
    let pw = fin(input.provided_exit_width_mm, "provided_exit_width_mm")?;
    let wpp = fin(
        input
            .width_per_person_mm
            .unwrap_or(DEFAULT_EXIT_WIDTH_PER_PERSON_MM),
        "width_per_person_mm",
    )?;
    if a < 0.0 || lf <= 0.0 || pw < 0.0 || wpp <= 0.0 {
        return Err(check_egress_err());
    }
    let n = format!("{:.0}", (a / lf - 1e-9).max(0.0).ceil())
        .parse::<u32>()
        .map_err(|err| bad(&format!("occupant load overflow: {err}")))?;
    let req_e = required_exits_for(n);
    let req_w = f64::from(n) * wpp;
    let wp = pw + 1e-9 >= req_w;
    let ep = input.provided_exits >= req_e;
    Ok(EgressResult {
        space: input.space.clone(),
        occupant_load: n,
        required_exits: req_e,
        provided_exits: input.provided_exits,
        required_exit_width_mm: req_w,
        provided_exit_width_mm: pw,
        width_pass: wp,
        exits_pass: ep,
        pass: wp && ep,
    })
}

pub fn check_site_datums(
    reference_datum_m: f64,
    tolerance_m: f64,
    points: &[DatumPoint],
) -> Result<DatumCheckResult, AecError> {
    let r = fin(reference_datum_m, "reference_datum_m")?;
    let t = fin(tolerance_m, "tolerance_m")?;
    if t < 0.0 {
        return Err(bad("tolerance_m must be >= 0"));
    }
    let (mut max_d, mut ms) = (0.0_f64, Vec::new());
    for p in points {
        let decl = fin(p.declared_elevation_m, "declared_elevation_m")?;
        let off = fin(p.datum_offset_m, "datum_offset_m")?;
        let dev = (off - r).abs();
        max_d = max_d.max(dev);
        if dev > t {
            ms.push(DatumMismatch {
                name: p.name.clone(),
                expected_m: r,
                actual_m: off,
                deviation_m: dev,
            });
        }
        if let Some(sv) = p.surveyed_elevation_m {
            let s = fin(sv, "surveyed_elevation_m")?;
            let exp = decl + (off - r);
            let ed = (s - exp).abs();
            max_d = max_d.max(ed);
            if ed > t {
                ms.push(DatumMismatch {
                    name: p.name.clone(),
                    expected_m: exp,
                    actual_m: s,
                    deviation_m: ed,
                });
            }
        }
    }
    Ok(DatumCheckResult {
        reference_datum_m: r,
        max_deviation_m: max_d,
        tolerance_m: t,
        pass: ms.is_empty(),
        mismatches: ms,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoadJob {
    dead_kn: f64,
    live_kn: f64,
    wind_kn: f64,
    seismic_kn: f64,
    capacity_kn: Option<f64>,
    #[serde(default)]
    standard: LoadStandard,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeflJob {
    #[serde(default)]
    id: Option<String>,
    span_m: f64,
    deflection_m: f64,
    service: MemberService,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DriftJob {
    story: String,
    drift_m: f64,
    story_height_m: f64,
    load_kind: LateralLoadKind,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EgressJob {
    space: String,
    area_m2: f64,
    load_factor_m2: f64,
    provided_exit_width_m: f64,
    provided_exits: u32,
    width_per_person_mm: Option<f64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DatumJob {
    reference_datum_m: f64,
    #[serde(default)]
    tolerance_m: f64,
    #[serde(default)]
    points: Vec<DatumPoint>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AecJob {
    loads: Option<LoadJob>,
    #[serde(default)]
    deflections: Vec<DeflJob>,
    #[serde(default)]
    drifts: Vec<DriftJob>,
    #[serde(default)]
    egress: Vec<EgressJob>,
    datums: Option<DatumJob>,
}

fn fault(path: &str, err: AecError) -> Fault {
    Fault {
        path: path.to_owned(),
        message: err.to_string(),
        fix: "correct aec inputs".to_owned(),
    }
}

enum Outcome {
    Fail,
    Pass,
}

fn least(
    path: &str,
    check: String,
    say: String,
    value: f64,
    limit: f64,
    unit: &'static str,
    pass: Outcome,
) -> Finding {
    Finding {
        path: path.to_owned(),
        check,
        say,
        value,
        sign: Sign::Least,
        limit,
        unit,
        pass: matches!(pass, Outcome::Pass),
    }
}

fn run(node: &Node, answer: &mut Answer) -> Result<(), Fault> {
    let job: AecJob = node.record(HINT, Scale::Metres)?;
    let path = node.path.as_str();
    let before = answer.findings.len() + answer.skipped.len();
    let f = |e| fault(path, e);
    if let Some(l) = &job.loads {
        let d = LoadDemand {
            dead_kn: l.dead_kn,
            live_kn: l.live_kn,
            wind_kn: l.wind_kn,
            seismic_kn: l.seismic_kn,
        };
        let env = evaluate_load_combinations(&d, l.standard).map_err(f)?;
        match l.capacity_kn {
            Some(cap) => answer.findings.push(
                Finding::most(
                    path,
                    "load_envelope",
                    env.governing_kn,
                    fin(cap, "capacity_kn").map_err(f)?,
                    "kN",
                )
                .say(format!("governing combo {}", env.governing_label)),
            ),
            None => answer.skipped.push(format!(
                "{path} combo {} ({:.2} kN)",
                env.governing_label, env.governing_kn
            )),
        }
    }
    for (idx, d) in job.deflections.iter().enumerate() {
        let r = check_deflection(&DeflectionCheckInput {
            span_mm: d.span_m * 1e3,
            deflection_mm: d.deflection_m * 1e3,
            service: d.service,
        })
        .map_err(f)?;
        let tag =
            d.id.as_deref()
                .map_or_else(|| format!("member_{}", idx + 1), str::to_owned);
        answer.findings.push(
            Finding::most(
                path,
                &format!("deflection:{tag}"),
                r.deflection_mm,
                r.limit_mm,
                "mm",
            )
            .say(r.service.label()),
        );
    }
    for d in &job.drifts {
        let r = check_story_drift(&DriftCheckInput {
            story: d.story.clone(),
            drift_mm: d.drift_m * 1e3,
            story_height_mm: d.story_height_m * 1e3,
            load_kind: d.load_kind,
        })
        .map_err(f)?;
        answer.findings.push(
            Finding::most(
                path,
                &format!("drift:{}", r.story),
                r.ratio,
                r.limit_ratio,
                "ratio",
            )
            .say(r.load_kind.label()),
        );
    }
    for g in &job.egress {
        let r = check_egress(&EgressInput {
            space: g.space.clone(),
            area_m2: g.area_m2,
            load_factor_m2: g.load_factor_m2,
            provided_exit_width_mm: g.provided_exit_width_m * 1e3,
            provided_exits: g.provided_exits,
            width_per_person_mm: g.width_per_person_mm,
        })
        .map_err(f)?;
        let say = format!("occupant load {}", r.occupant_load);
        answer.findings.push(least(
            path,
            format!("egress_width:{}", r.space),
            say.clone(),
            r.provided_exit_width_mm,
            r.required_exit_width_mm,
            "mm",
            if r.width_pass {
                Outcome::Pass
            } else {
                Outcome::Fail
            },
        ));
        answer.findings.push(least(
            path,
            format!("egress_exits:{}", r.space),
            say,
            f64::from(r.provided_exits),
            f64::from(r.required_exits),
            "exits",
            if r.exits_pass {
                Outcome::Pass
            } else {
                Outcome::Fail
            },
        ));
    }
    if let Some(d) = &job.datums {
        let r = check_site_datums(d.reference_datum_m, d.tolerance_m, &d.points).map_err(f)?;
        answer.findings.push(
            Finding::most(
                path,
                "datum_consistency",
                r.max_deviation_m,
                r.tolerance_m,
                "m",
            )
            .say(format!("{} mismatch(es)", r.mismatches.len())),
        );
    }
    if answer.findings.len() + answer.skipped.len() == before {
        answer
            .skipped
            .push(format!("{path} gives {HINT} no checks"));
    }
    Ok(())
}

fn check(design: &Design) -> Result<Answer, Fault> {
    let mut answer = Answer::default();
    for node in design.root.walk() {
        if node.fact(HINT).is_some() {
            run(node, &mut answer)?;
        }
    }
    Ok(answer)
}

#[cfg(test)]
#[path = "aec.test.rs"]
mod tests;
