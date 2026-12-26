use arc::Record;

const DRIVE: &str = r#"arc 0.1.0

part drive {
  in speed = 13.877 rpm
  in power = 15 kW
  material = "C45"
  body = cylinder { d = 40 mm, length = 120 mm }
  cad = {
    language = "vi"
    notes = ["Output speed 13,897 rpm", "Motor 11 kW", "Thread M10x1.5, fit 40k6, class 8.8", "ISO 2768-mK", "20.12.2026", "Speed " + speed]
  }
}
"#;

fn said(name: &str, text: &str) -> Vec<String> {
    let folder = crate::place::own(module_path!()).join(format!("stale_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("drive.arcl"), text).unwrap();
    let record = Record::read(&folder).unwrap();
    let notes = record.check().notes;
    let stale = notes.into_iter().map(|note| note.message);
    stale
        .filter(|message| message.contains("typed by hand"))
        .collect()
}

#[test]
fn a_typed_number_that_left_the_design_is_named() {
    let said = said("typed", DRIVE);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said.iter()
            .any(|one| one.contains("13,897") && one.contains("speed")),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|one| one.contains("`11 kW`") && one.contains("power")),
        "{said:?}"
    );
}

#[test]
fn a_number_that_follows_the_design_is_not_named() {
    let kept = DRIVE
        .replace("13,897", "13,877")
        .replace("Motor 11 kW", "Motor 15 kW");
    assert_eq!(said("kept", &kept), Vec::<String>::new());
}
