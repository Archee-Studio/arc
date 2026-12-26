use super::*;
#[test]
fn rejects_silent_breaks_and_early_removal() {
    let old = surface::collect(SUPPORTED_MIN).unwrap();
    let now = surface::collect(SUPPORTED_MAX).unwrap();
    assert!(compare(&old, &now).is_ok());
    let mut changed = now.clone();
    changed.remove("builtin.abs");
    changed.get_mut("unit.mm").unwrap().signature.push('!');
    changed.get_mut("cad.oil").unwrap().stage = Stage::Removed {
        since: SUPPORTED_MAX,
    };
    let errors = compare(&now, &changed).unwrap_err();
    for name in ["builtin.abs", "unit.mm", "cad.oil"] {
        assert!(errors.contains(name))
    }
    assert!(guide(&now).contains("cad.medium"));
}
