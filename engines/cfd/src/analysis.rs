use arc_design::{Answer, Finding};

use crate::heat::HeatSolution;
use crate::network::{FlowCase, NetworkSolution, TOLERANCE};

pub(crate) const MASS_BALANCE_LIMIT: f64 = 1e-6;
pub(crate) const ENERGY_BALANCE_LIMIT: f64 = 1e-6;

#[must_use]
pub fn judge(
    case: &FlowCase,
    solution: &NetworkSolution,
    heat: Option<&HeatSolution>,
    path: &str,
) -> Answer {
    let id = &case.id;
    let mut answer = Answer::default();
    let balance = heat.map(|heat| heat.energy_balance);
    let hottest = heat.map(HeatSolution::max_temperature_c);
    let rows = [
        (
            "converged",
            Some(solution.residual),
            Some(TOLERANCE),
            "",
            "the solution is settled",
        ),
        (
            "mass_balance",
            Some(solution.mass_balance),
            Some(MASS_BALANCE_LIMIT),
            "",
            "flow in matches flow out at every free node",
        ),
        (
            "velocity",
            Some(solution.max_velocity_m_s()),
            case.velocity_limit_m_s,
            "m/s",
            "the fastest branch",
        ),
        (
            "pressure_drop",
            Some(solution.pressure_spread_pa()),
            case.available_head_pa,
            "Pa",
            "the whole pressure drop against the available head",
        ),
        (
            "energy_balance",
            balance,
            Some(ENERGY_BALANCE_LIMIT),
            "",
            "heat in matches what the flow carries out",
        ),
        (
            "temperature",
            hottest,
            case.temperature_limit_c,
            "degC",
            "the hottest wall or heat sink base",
        ),
    ];
    for (check, value, limit, unit, say) in rows {
        match (value, limit) {
            (Some(value), Some(limit)) => answer
                .findings
                .push(Finding::most(path, check, value, limit, unit).say(format!("{id}: {say}"))),
            (Some(_), None) => answer
                .skipped
                .push(format!("{path} case {id} gives no limit for {check}")),
            (None, _) => {}
        }
    }
    answer
}
