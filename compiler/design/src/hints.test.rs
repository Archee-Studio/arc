use std::collections::BTreeSet;

use super::{CAD_HINTS, HintStatus, Rewrite, cad_hint_spec, deprecation_message};

#[test]
fn registry_has_unique_names_and_valid_targets() {
    let mut seen = BTreeSet::new();
    for spec in CAD_HINTS {
        assert!(seen.insert(spec.name), "duplicate hint {}", spec.name);
        if let HintStatus::Deprecated { into, .. } = spec.status {
            let target = cad_hint_spec(into).expect("missing deprecation target");
            assert_eq!(target.status, HintStatus::Active);
        }
    }
    assert_eq!(
        cad_hint_spec("medium").map(|s| s.status),
        Some(HintStatus::Active)
    );
    assert_eq!(
        cad_hint_spec("oil").map(|s| s.status),
        Some(HintStatus::Deprecated {
            since: "0.2",
            into: "medium",
            note: "use cad.medium for any liquid, gas, or bulk medium",
            rewrite: Rewrite::WrapListWithKind("oil"),
        })
    );
    let msg = deprecation_message("oil").expect("message");
    assert!(msg.contains("cad.oil") && msg.contains("cad.medium") && msg.contains("--fix"));
    assert!(deprecation_message("medium").is_none());
}
