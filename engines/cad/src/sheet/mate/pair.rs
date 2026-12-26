#[must_use]
pub(super) fn fit<'a>(
    hole: Option<&'a str>,
    pin: Option<&'a str>,
) -> Option<(&'a str, Option<&'a str>)> {
    let hole = hole.filter(|text| !text.is_empty());
    let pin = pin.filter(|text| !text.is_empty());
    match (hole, pin) {
        (Some(hole), Some(pin)) if !hole.contains('/') && !pin.contains('/') => {
            Some((hole, Some(pin)))
        }
        (Some(fit), _) if fit.contains('/') => Some((fit, None)),
        (_, Some(fit)) if fit.contains('/') => Some((fit, None)),
        (Some(fit), _) | (None, Some(fit)) => Some((fit, None)),
        (None, None) => None,
    }
}
