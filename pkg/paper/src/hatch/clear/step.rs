pub(crate) const LEAST: f64 = 1.0;
pub(crate) const ENOUGH: f64 = 500.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Stop,
    Keep,
    Again,
}

#[must_use]
pub(crate) fn step(cost: f64, best: Option<f64>) -> Step {
    let Some(best) = best else {
        return if cost < LEAST {
            Step::Keep
        } else {
            Step::Again
        };
    };
    if cost < best {
        if cost >= ENOUGH && cost + LEAST <= best {
            Step::Again
        } else {
            Step::Keep
        }
    } else {
        Step::Stop
    }
}
