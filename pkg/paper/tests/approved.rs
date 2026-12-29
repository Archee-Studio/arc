use std::fs;

use arc_paper::model;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../std/kits/gearbox/");

const APPROVED: [(&str, &str, &str, usize); 2] = [
    (
        "assembly",
        "golden",
        "f6e87204d5c3094ed2c985249f7685b0eca106d1ca4f4b5ae6856f416bf9acfa",
        300_000,
    ),
    (
        "gear",
        "golden_gear",
        "d49987aa5da6c0f623f6e121cb8f37ccdc8dec14ba63de78cf27aeac07e483b7",
        25_000,
    ),
];

fn render_sheet(name: &str) -> String {
    let read = |file: &str| fs::read_to_string(format!("{KIT}{file}")).ok();
    let drawn = model(&format!("{name}.arcl"), &read).map(|m| m.draw().svg());
    assert!(drawn.is_ok(), "{name}: {:?}", drawn.err());
    drawn.unwrap_or_default()
}

#[test]
fn gearbox_sheets_are_the_approved_ones() {
    for (name, file, expected, min_bytes) in APPROVED {
        let svg = render_sheet(file);
        assert!(svg.starts_with("<svg"), "{name} svg missing root element");
        assert!(svg.contains("viewBox="), "{name} svg missing viewBox");
        assert!(
            svg.len() >= min_bytes,
            "{name} svg unexpectedly small: {} < {min_bytes}",
            svg.len()
        );
        assert!(!svg.contains("NaN"), "{name} svg contains NaN");
        let actual = blake3::hash(svg.as_bytes()).to_hex().to_string();
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        assert_eq!(
            expected, actual,
            "{name} sheet moved: compare it with the golden by eye and by pixel, then update APPROVED"
        );
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        {
            let _ = expected;
            let again = blake3::hash(render_sheet(file).as_bytes()).to_hex().to_string();
            assert_eq!(actual, again, "{name} sheet is non-deterministic");
        }
    }
}
