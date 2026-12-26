use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::folder::record::Problem;

use super::problem;

pub(super) const SCHEMA_EXAMPLE: &str = r#"{"version":1,"revision":"A","datums":[{"name":"A","part":"p"}],"fits":[{"part":"p","feature":"d","diameter_mm":40,"fit":"k6"}],"sizes":[{"name":"len","target_mm":100,"tol_mm":0.1,"part":"p"}],"power":[{"name":"in","power_kw":1.0}],"interface":{"revision":"A","bbox_mm":{"min":[0,0,0],"max":[100,100,50]},"mounting":[{"name":"base","center_mm":[50,50,0],"axis":[0,0,1],"pcd_mm":80,"hole_count":4,"hole_diameter_mm":9}],"mass":{"mass_kg":2.5,"max_kg":3.0}},"deliverables":{"assembly":true,"dossier":true,"detail_sheets":[{"part":"p","require_gdt":true,"require_ra":true}]}}"#;

const AXES: [&str; 3] = ["x", "y", "z"];
const MASS_EPS_KG: f64 = 1e-9;
const NORM_EPS: f64 = 1e-12;
const ANGLE_EPS_RAD: f64 = 1e-6;

const fn default_axis() -> [f64; 3] {
    [0.0, 0.0, 1.0]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvelopeMm {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoltCircle {
    pub name: String,
    pub center_mm: [f64; 3],
    #[serde(default = "default_axis")]
    pub axis: [f64; 3],
    pub pcd_mm: f64,
    pub hole_count: u32,
    pub hole_diameter_mm: f64,
    #[serde(default)]
    pub phase_deg: f64,
    #[serde(default)]
    pub fixtures: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MassBudgetKg {
    pub mass_kg: f64,
    #[serde(default)]
    pub max_kg: Option<f64>,
    #[serde(default)]
    pub min_kg: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostDelta {
    #[serde(default)]
    pub unit_cost_usd: Option<f64>,
    #[serde(default)]
    pub tooling_cost_usd: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterfaceContract {
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default)]
    pub bbox_mm: Option<EnvelopeMm>,
    #[serde(default)]
    pub mounting: Vec<BoltCircle>,
    #[serde(default)]
    pub mass: Option<MassBudgetKg>,
    #[serde(default)]
    pub cost: Option<CostDelta>,
    #[serde(default)]
    pub internal_hash: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EcoClassification {
    Interchangeable,
    Breaking,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum InterfaceViolation {
    EnvelopeExceeded {
        axis: String,
        side: String,
        prev_mm: f64,
        next_mm: f64,
        delta_mm: f64,
        tolerance_mm: f64,
    },
    EnvelopeMissing,
    EnvelopeAdded,
    MountingRemoved {
        name: String,
        fixtures: Vec<String>,
    },
    MountingAdded {
        name: String,
    },
    MountingShifted {
        name: String,
        axis: String,
        prev_mm: f64,
        next_mm: f64,
        delta_mm: f64,
        tolerance_mm: f64,
        fixtures: Vec<String>,
    },
    MountingPcdChanged {
        name: String,
        prev_mm: f64,
        next_mm: f64,
        delta_mm: f64,
        tolerance_mm: f64,
        fixtures: Vec<String>,
    },
    MountingHoleCountChanged {
        name: String,
        prev: u32,
        next: u32,
        fixtures: Vec<String>,
    },
    MountingHoleDiameterChanged {
        name: String,
        prev_mm: f64,
        next_mm: f64,
        delta_mm: f64,
        tolerance_mm: f64,
        fixtures: Vec<String>,
    },
    MountingPhaseChanged {
        name: String,
        prev_deg: f64,
        next_deg: f64,
        delta_deg: f64,
        fixtures: Vec<String>,
    },
    MountingAxisChanged {
        name: String,
        prev: [f64; 3],
        next: [f64; 3],
        angle_deg: f64,
        fixtures: Vec<String>,
    },
    MassBudgetExceeded {
        prev_kg: f64,
        next_kg: f64,
        delta_kg: f64,
        limit_kg: f64,
    },
    MassBudgetUnderrun {
        prev_kg: f64,
        next_kg: f64,
        delta_kg: f64,
        limit_kg: f64,
    },
    MassMissing,
    InvalidInput {
        field: String,
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EcoEvaluation {
    pub classification: EcoClassification,
    pub form_fit_function: bool,
    pub internal_changed: bool,
    pub revision_bumped: bool,
    pub prev_revision: Option<String>,
    pub next_revision: Option<String>,
    pub tolerance_mm: f64,
    pub mass_delta_kg: Option<f64>,
    pub unit_cost_delta_usd: Option<f64>,
    pub tooling_cost_delta_usd: Option<f64>,
    pub affected_fixtures: Vec<String>,
    pub violations: Vec<InterfaceViolation>,
}

#[must_use]
pub fn evaluate_eco_contract(
    prev: &InterfaceContract,
    next: &InterfaceContract,
    tolerance_mm: f64,
) -> EcoEvaluation {
    let mut violations = Vec::new();
    let mut fixtures = BTreeSet::new();

    if !tolerance_mm.is_finite() || tolerance_mm < 0.0 {
        bad(
            &mut violations,
            "tolerance_mm".to_owned(),
            format!("must be finite and non-negative, got {tolerance_mm}"),
        );
    } else {
        validate_shape("prev", prev, &mut violations);
        validate_shape("next", next, &mut violations);
        if violations.is_empty() {
            compare_envelope(
                prev.bbox_mm.as_ref(),
                next.bbox_mm.as_ref(),
                tolerance_mm,
                &mut violations,
            );
            compare_mounting(
                &prev.mounting,
                &next.mounting,
                tolerance_mm,
                &mut violations,
                &mut fixtures,
            );
            compare_mass(prev.mass.as_ref(), next.mass.as_ref(), &mut violations);
        }
    }

    let form_fit_function = violations.is_empty();
    let internal_changed = prev.internal_hash != next.internal_hash
        && (prev.internal_hash.is_some() || next.internal_hash.is_some());
    let revision_bumped = next.revision.is_some() && prev.revision != next.revision;
    let mass_delta_kg = prev
        .mass
        .as_ref()
        .zip(next.mass.as_ref())
        .map(|(p, n)| n.mass_kg - p.mass_kg);
    let unit_cost_delta_usd = cost_delta(prev, next, |c| c.unit_cost_usd);
    let tooling_cost_delta_usd = cost_delta(prev, next, |c| c.tooling_cost_usd);

    EcoEvaluation {
        classification: if form_fit_function {
            EcoClassification::Interchangeable
        } else {
            EcoClassification::Breaking
        },
        form_fit_function,
        internal_changed,
        revision_bumped,
        prev_revision: prev.revision.clone(),
        next_revision: next.revision.clone(),
        tolerance_mm,
        mass_delta_kg,
        unit_cost_delta_usd,
        tooling_cost_delta_usd,
        affected_fixtures: fixtures.into_iter().collect(),
        violations,
    }
}

pub(super) fn validate_interface(file: &str, iface: &InterfaceContract, out: &mut Vec<Problem>) {
    let mut violations = Vec::new();
    validate_shape("interface", iface, &mut violations);
    for v in violations {
        if let InterfaceViolation::InvalidInput { field, reason } = v {
            out.push(problem(
                file,
                field.clone(),
                format!("invalid contract {field}: {reason}"),
                format!("fix `{field}` in `{file}`"),
            ));
        }
    }
}

fn cost_delta(
    prev: &InterfaceContract,
    next: &InterfaceContract,
    pick: impl Fn(&CostDelta) -> Option<f64>,
) -> Option<f64> {
    prev.cost
        .as_ref()
        .and_then(&pick)
        .zip(next.cost.as_ref().and_then(pick))
        .map(|(a, b)| b - a)
}

fn bad(out: &mut Vec<InterfaceViolation>, field: String, reason: String) {
    out.push(InterfaceViolation::InvalidInput { field, reason });
}

#[derive(Clone, Copy)]
enum BoundKind {
    NonNegative,
    Positive,
}

fn check_bound(out: &mut Vec<InterfaceViolation>, field: String, val: f64, kind: BoundKind) {
    let invalid = match kind {
        BoundKind::Positive => !val.is_finite() || val <= 0.0,
        BoundKind::NonNegative => !val.is_finite() || val < 0.0,
    };
    if invalid {
        let label = match kind {
            BoundKind::Positive => "positive",
            BoundKind::NonNegative => "non-negative",
        };
        bad(out, field, format!("must be finite and {label}, got {val}"));
    }
}

fn validate_shape(prefix: &str, iface: &InterfaceContract, out: &mut Vec<InterfaceViolation>) {
    if let Some(env) = &iface.bbox_mm {
        validate_envelope(prefix, env, out);
    }
    let mut seen = BTreeSet::new();
    for bc in &iface.mounting {
        validate_mount_circle(prefix, bc, &mut seen, out);
    }
    if let Some(mass) = &iface.mass {
        validate_mass(prefix, mass, out);
    }
}

fn validate_envelope(prefix: &str, env: &EnvelopeMm, out: &mut Vec<InterfaceViolation>) {
    for (axis, (lo, hi)) in AXES.iter().zip(env.min.into_iter().zip(env.max)) {
        if !lo.is_finite() || !hi.is_finite() || lo > hi {
            bad(
                out,
                format!("{prefix}.bbox_mm.{axis}"),
                format!("invalid bounds [{lo}, {hi}]"),
            );
        }
    }
}

fn validate_mount_circle(
    prefix: &str,
    bc: &BoltCircle,
    seen: &mut BTreeSet<String>,
    out: &mut Vec<InterfaceViolation>,
) {
    let name = bc.name.trim();
    if name.is_empty() {
        bad(
            out,
            format!("{prefix}.mounting"),
            "mount circle name must not be empty".to_owned(),
        );
        return;
    }
    let base = format!("{prefix}.mounting.{name}");
    if !seen.insert(name.to_owned()) {
        bad(out, base.clone(), "duplicate mount circle name".to_owned());
    }
    if bc.center_mm.iter().any(|v| !v.is_finite()) {
        bad(
            out,
            format!("{base}.center_mm"),
            "coordinates must be finite".to_owned(),
        );
    }
    if normalize(bc.axis).is_none() {
        bad(
            out,
            format!("{base}.axis"),
            "axis must be finite and non-zero".to_owned(),
        );
    }
    check_bound(
        out,
        format!("{base}.pcd_mm"),
        bc.pcd_mm,
        BoundKind::NonNegative,
    );
    if bc.hole_count == 0 {
        bad(
            out,
            format!("{base}.hole_count"),
            "must be greater than zero".to_owned(),
        );
    }
    check_bound(
        out,
        format!("{base}.hole_diameter_mm"),
        bc.hole_diameter_mm,
        BoundKind::Positive,
    );
    if !bc.phase_deg.is_finite() {
        bad(
            out,
            format!("{base}.phase_deg"),
            "must be finite".to_owned(),
        );
    }
}

fn validate_mass(prefix: &str, mass: &MassBudgetKg, out: &mut Vec<InterfaceViolation>) {
    check_bound(
        out,
        format!("{prefix}.mass.mass_kg"),
        mass.mass_kg,
        BoundKind::NonNegative,
    );
    if let Some(max_kg) = mass.max_kg {
        check_bound(
            out,
            format!("{prefix}.mass.max_kg"),
            max_kg,
            BoundKind::NonNegative,
        );
    }
    if let Some(min_kg) = mass.min_kg {
        check_bound(
            out,
            format!("{prefix}.mass.min_kg"),
            min_kg,
            BoundKind::NonNegative,
        );
    }
    if let (Some(lo), Some(hi)) = (mass.min_kg, mass.max_kg)
        && lo > hi
    {
        bad(
            out,
            format!("{prefix}.mass"),
            format!("min_kg ({lo}) exceeds max_kg ({hi})"),
        );
    }
}

fn compare_envelope(
    prev: Option<&EnvelopeMm>,
    next: Option<&EnvelopeMm>,
    tol: f64,
    out: &mut Vec<InterfaceViolation>,
) {
    match (prev, next) {
        (None, None) => {}
        (Some(_), None) => out.push(InterfaceViolation::EnvelopeMissing),
        (None, Some(_)) => out.push(InterfaceViolation::EnvelopeAdded),
        (Some(p), Some(n)) => compare_envelope_bounds(p, n, tol, out),
    }
}

fn compare_envelope_bounds(
    p: &EnvelopeMm,
    n: &EnvelopeMm,
    tol: f64,
    out: &mut Vec<InterfaceViolation>,
) {
    for (axis, ((p_lo, n_lo), (p_hi, n_hi))) in AXES.iter().zip(
        p.min
            .into_iter()
            .zip(n.min)
            .zip(p.max.into_iter().zip(n.max)),
    ) {
        let min_d = n_lo - p_lo;
        if min_d < -tol {
            out.push(InterfaceViolation::EnvelopeExceeded {
                axis: (*axis).to_owned(),
                side: "min".to_owned(),
                prev_mm: p_lo,
                next_mm: n_lo,
                delta_mm: min_d,
                tolerance_mm: tol,
            });
        }
        let max_d = n_hi - p_hi;
        if max_d > tol {
            out.push(InterfaceViolation::EnvelopeExceeded {
                axis: (*axis).to_owned(),
                side: "max".to_owned(),
                prev_mm: p_hi,
                next_mm: n_hi,
                delta_mm: max_d,
                tolerance_mm: tol,
            });
        }
    }
}

fn record_fixtures(list: &[String], affected: &mut BTreeSet<String>) {
    affected.extend(list.iter().cloned());
}

fn compare_mounting(
    prev: &[BoltCircle],
    next: &[BoltCircle],
    tol: f64,
    out: &mut Vec<InterfaceViolation>,
    affected: &mut BTreeSet<String>,
) {
    let prev_map: BTreeMap<&str, &BoltCircle> = prev.iter().map(|b| (b.name.trim(), b)).collect();
    let next_map: BTreeMap<&str, &BoltCircle> = next.iter().map(|b| (b.name.trim(), b)).collect();
    let names: BTreeSet<&str> = prev_map.keys().chain(next_map.keys()).copied().collect();
    for name in names {
        match (prev_map.get(name).copied(), next_map.get(name).copied()) {
            (Some(p), None) => {
                record_fixtures(&p.fixtures, affected);
                out.push(InterfaceViolation::MountingRemoved {
                    name: name.to_owned(),
                    fixtures: p.fixtures.clone(),
                });
            }
            (None, Some(_)) => out.push(InterfaceViolation::MountingAdded {
                name: name.to_owned(),
            }),
            (Some(p), Some(n)) => compare_mount_circle(name, p, n, tol, out, affected),
            (None, None) => {}
        }
    }
}

fn compare_mount_circle(
    name: &str,
    p: &BoltCircle,
    n: &BoltCircle,
    tol: f64,
    out: &mut Vec<InterfaceViolation>,
    affected: &mut BTreeSet<String>,
) {
    compare_center(name, p, n, tol, out, affected);
    compare_pattern(name, p, n, tol, out, affected);
    compare_axis(name, p, n, tol, out, affected);
}

fn compare_center(
    name: &str,
    p: &BoltCircle,
    n: &BoltCircle,
    tol: f64,
    out: &mut Vec<InterfaceViolation>,
    affected: &mut BTreeSet<String>,
) {
    let mut axis_shifted = false;
    for (axis, (pv, nv)) in AXES.iter().zip(p.center_mm.into_iter().zip(n.center_mm)) {
        let delta = nv - pv;
        if delta.abs() > tol {
            axis_shifted = true;
            record_fixtures(&p.fixtures, affected);
            out.push(InterfaceViolation::MountingShifted {
                name: name.to_owned(),
                axis: (*axis).to_owned(),
                prev_mm: pv,
                next_mm: nv,
                delta_mm: delta,
                tolerance_mm: tol,
                fixtures: p.fixtures.clone(),
            });
        }
    }
    if !axis_shifted {
        let dist = dist3(p.center_mm, n.center_mm);
        if dist > tol {
            record_fixtures(&p.fixtures, affected);
            out.push(InterfaceViolation::MountingShifted {
                name: name.to_owned(),
                axis: "xyz".to_owned(),
                prev_mm: 0.0,
                next_mm: dist,
                delta_mm: dist,
                tolerance_mm: tol,
                fixtures: p.fixtures.clone(),
            });
        }
    }
}

fn compare_pattern(
    name: &str,
    p: &BoltCircle,
    n: &BoltCircle,
    tol: f64,
    out: &mut Vec<InterfaceViolation>,
    affected: &mut BTreeSet<String>,
) {
    let pcd_delta = n.pcd_mm - p.pcd_mm;
    if pcd_delta.abs() > tol {
        record_fixtures(&p.fixtures, affected);
        out.push(InterfaceViolation::MountingPcdChanged {
            name: name.to_owned(),
            prev_mm: p.pcd_mm,
            next_mm: n.pcd_mm,
            delta_mm: pcd_delta,
            tolerance_mm: tol,
            fixtures: p.fixtures.clone(),
        });
    }
    if n.hole_count != p.hole_count {
        record_fixtures(&p.fixtures, affected);
        out.push(InterfaceViolation::MountingHoleCountChanged {
            name: name.to_owned(),
            prev: p.hole_count,
            next: n.hole_count,
            fixtures: p.fixtures.clone(),
        });
    }
    let dia_delta = n.hole_diameter_mm - p.hole_diameter_mm;
    if dia_delta.abs() > tol {
        record_fixtures(&p.fixtures, affected);
        out.push(InterfaceViolation::MountingHoleDiameterChanged {
            name: name.to_owned(),
            prev_mm: p.hole_diameter_mm,
            next_mm: n.hole_diameter_mm,
            delta_mm: dia_delta,
            tolerance_mm: tol,
            fixtures: p.fixtures.clone(),
        });
    }
    if p.hole_count == n.hole_count && p.hole_count > 0 && p.pcd_mm > 0.0 {
        let delta_deg = wrapped_phase_delta(p.phase_deg, n.phase_deg, p.hole_count);
        if 0.5 * p.pcd_mm * delta_deg.abs().to_radians() > tol {
            record_fixtures(&p.fixtures, affected);
            out.push(InterfaceViolation::MountingPhaseChanged {
                name: name.to_owned(),
                prev_deg: p.phase_deg,
                next_deg: n.phase_deg,
                delta_deg,
                fixtures: p.fixtures.clone(),
            });
        }
    }
}

fn compare_axis(
    name: &str,
    p: &BoltCircle,
    n: &BoltCircle,
    tol: f64,
    out: &mut Vec<InterfaceViolation>,
    affected: &mut BTreeSet<String>,
) {
    let (Some(up), Some(un)) = (normalize(p.axis), normalize(n.axis)) else {
        return;
    };
    let angle_rad = dot3(up, un).clamp(-1.0, 1.0).acos();
    let shift_mm = if p.pcd_mm > 0.0 {
        0.5 * p.pcd_mm * angle_rad.sin()
    } else {
        f64::INFINITY
    };
    if angle_rad > ANGLE_EPS_RAD && shift_mm > tol {
        record_fixtures(&p.fixtures, affected);
        out.push(InterfaceViolation::MountingAxisChanged {
            name: name.to_owned(),
            prev: p.axis,
            next: n.axis,
            angle_deg: angle_rad.to_degrees(),
            fixtures: p.fixtures.clone(),
        });
    }
}

fn compare_mass(
    prev: Option<&MassBudgetKg>,
    next: Option<&MassBudgetKg>,
    out: &mut Vec<InterfaceViolation>,
) {
    let Some(p) = prev else {
        return;
    };
    let Some(n) = next else {
        out.push(InterfaceViolation::MassMissing);
        return;
    };
    if let Some(max_kg) = p.max_kg
        && n.mass_kg > max_kg + MASS_EPS_KG
    {
        out.push(InterfaceViolation::MassBudgetExceeded {
            prev_kg: p.mass_kg,
            next_kg: n.mass_kg,
            delta_kg: n.mass_kg - p.mass_kg,
            limit_kg: max_kg,
        });
    }
    if let Some(min_kg) = p.min_kg
        && n.mass_kg < min_kg - MASS_EPS_KG
    {
        out.push(InterfaceViolation::MassBudgetUnderrun {
            prev_kg: p.mass_kg,
            next_kg: n.mass_kg,
            delta_kg: n.mass_kg - p.mass_kg,
            limit_kg: min_kg,
        });
    }
}

fn wrapped_phase_delta(prev_deg: f64, next_deg: f64, hole_count: u32) -> f64 {
    let step = 360.0 / f64::from(hole_count);
    let mut delta = (next_deg - prev_deg).rem_euclid(step);
    if delta > step * 0.5 {
        delta -= step;
    }
    delta
}

fn dot3([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> f64 {
    ax * bx + ay * by + az * bz
}

fn dist3([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> f64 {
    let (dx, dy, dz) = (bx - ax, by - ay, bz - az);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn normalize([x, y, z]: [f64; 3]) -> Option<[f64; 3]> {
    if !x.is_finite() || !y.is_finite() || !z.is_finite() {
        return None;
    }
    let len = dot3([x, y, z], [x, y, z]).sqrt();
    (len > NORM_EPS).then_some([x / len, y / len, z / len])
}
