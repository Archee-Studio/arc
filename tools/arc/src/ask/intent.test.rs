use std::collections::BTreeMap;

use super::*;
use crate::Record;

#[test]
fn extracts_datums_fits_and_callouts_from_design() {
    let src = "arc 0.1.0\n\npart shaft {\n  in d = 40 mm k6 given \"bearing seat\"\n  in length = 120 mm assumed \"envelope\"\n  check d > 10 mm, \"min shaft\"\n  body = cylinder { d = d, length = length }\n}\n";
    let record = Record::new(BTreeMap::from([("shaft.arcl".to_owned(), src.to_owned())]));
    let design = record.design("shaft.arcl", None).unwrap();
    let spec = extract_functional_spec(&design, StandardProfile::Iso1101);
    assert_eq!(spec.part, "shaft");
    assert!(!spec.datums.is_empty());
    assert_eq!(spec.datums[0].label, "A");
    assert_eq!(spec.mating_fits.len(), 1);
    assert_eq!(spec.mating_fits[0].fit, "k6");
    assert!(!spec.critical_surfaces.is_empty());
    assert!(spec.callouts.iter().any(|c| c.rationale == "bearing seat"));
    assert_eq!(spec.open_checks, 0);
    assert_eq!(spec.total_checks, 1);
}

#[test]
fn profile_clauses_switch_cleanly_for_asme() {
    let src = "arc 0.1.0\n\npart pin {\n  in d = 20 mm h7\n  body = cylinder { d = d, length = 50 mm }\n}\n";
    let record = Record::new(BTreeMap::from([("pin.arcl".to_owned(), src.to_owned())]));
    let design = record.design("pin.arcl", None).unwrap();
    let spec = extract_functional_spec(&design, StandardProfile::AsmeY145);
    assert_eq!(spec.datums[0].clause, "ASME Y14.5 §7");
    assert_eq!(spec.mating_fits[0].clause, "ASME B4.2");
}
