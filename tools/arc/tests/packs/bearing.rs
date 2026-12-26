mod brglife;
mod brgmount;
mod brgorient;
mod brgphys;

use arc_design::{bundled, share};

const BEARING_PACKS: [(&str, usize); 4] = [
    ("std/brgorient.arql", 14),
    ("std/brglife.arql", 14),
    ("std/brgphys.arql", 14),
    ("std/brgmount.arql", 14),
];

#[test]
fn all_bearing_packs_embedded_and_parse_cleanly() {
    let shared = share();
    let mut added = 0;
    for (pack, expected_count) in BEARING_PACKS {
        let name = pack.strip_prefix("std/").unwrap();
        assert!(
            shared.rules.iter().any(|(known, _)| *known == name),
            "{pack} missing from share().rules"
        );
        let text = bundled(pack).unwrap_or_else(|| panic!("{pack} missing from bundled()"));
        assert!(text.len() <= 20_480, "{pack} too big: {} B", text.len());
        assert!(
            !text
                .lines()
                .any(|line| line.trim_start().starts_with("//")
                    || line.trim_start().starts_with('#'))
                && !text.contains("/*"),
            "{pack} must not contain comments"
        );
        let src = arc_syntax::Source::new(pack, text);
        let (file, reports) = arc_syntax::parse(&src);
        assert!(reports.is_empty(), "{pack} parse reports: {reports:?}");
        assert_eq!(
            file.rules.len(),
            expected_count,
            "{pack} rule count mismatch"
        );
        added += file.rules.len();
    }
    assert_eq!(added, 56);
}
