use std::time::Instant;

use arc_cli::{EXIT_OK, run_cli};
use arc_sys::fs::{Fs, MemFs};

fn run(file: &str, source: &str, words: &[&str]) -> (i32, String, String, u128) {
    let mut fs = MemFs::new();
    let wrote = fs.write_atomic(file, source.as_bytes());
    assert!(wrote.is_ok(), "{wrote:?}");
    let args: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    let t0 = Instant::now();
    let out = run_cli(&args, &mut fs);
    (out.exit_code, out.stdout, out.stderr, t0.elapsed().as_millis())
}

#[test]
fn fast_check_catches_require_with_structured_json_and_hint() {
    let src = "pub part CheckDemo(d: Length = 20 mm) {\n    require d > 50 mm, \"shaft too thin for torque\"\n}\n";
    let (code, stdout, stderr, ms) = run("demo.arcl", src, &["check", "demo.arcl", "--json"]);
    assert_ne!(code, EXIT_OK, "out={stdout}\nerr={stderr}");
    assert!(ms < 200, "expected <200ms, got {ms}ms");
    assert!(stderr.contains("demo.arcl:2:"), "{stderr}");
    assert!(stderr.contains("shaft too thin for torque"), "{stderr}");
    for field in ["\"kind\":\"require\"", "\"line\":2", "\"message\":", "\"hint\":"] {
        assert!(stdout.contains(field), "missing {field} in {stdout}");
    }
}

#[test]
fn fast_check_catches_inverted_helix_powergraph_and_passes_opposite() {
    let bad = "pub part Pinion(teeth: Count = 20, module: Length = 3 mm, helix: Angle = 15 deg) {}\npub part Wheel(teeth: Count = 60, module: Length = 3 mm, helix: Angle = 15 deg) {}\npub part Pair() {\n    p = Pinion()\n    w = Wheel()\n    join w on p { mesh = true }\n}\n";
    let (code, stdout, stderr, ms) = run("pair.arcl", bad, &["check", "pair.arcl", "--json"]);
    assert_ne!(code, EXIT_OK, "out={stdout}\nerr={stderr}");
    assert!(ms < 200, "expected <200ms, got {ms}ms");
    assert!(stdout.contains("\"kind\":\"powergraph\""), "{stdout}");
    assert!(stdout.contains("PG-HELIX"), "{stdout}");
    assert!(stdout.contains("\"hint\":"), "{stdout}");

    let ok = bad.replace("Wheel(teeth: Count = 60, module: Length = 3 mm, helix: Angle = 15 deg)", "Wheel(teeth: Count = 60, module: Length = 3 mm, helix: Angle = -15 deg)");
    let (code, stdout, stderr, ms) = run("pair.arcl", &ok, &["check", "pair.arcl", "--json"]);
    assert_eq!(code, EXIT_OK, "out={stdout}\nerr={stderr}");
    assert!(ms < 200, "expected <200ms, got {ms}ms");
    assert!(stdout.contains("\"schema\":\"arc.powergraph.0.1.0\""), "{stdout}");
    assert!(stdout.contains("\"meshes\":1"), "{stdout}");
}

#[test]
fn map_ports_json_includes_powergraph_and_library_stays_clean() {
    let ok = "pub part Pinion(teeth: Count = 20, module: Length = 3 mm, helix: Angle = 15 deg) {}\npub part Wheel(teeth: Count = 60, module: Length = 3 mm, helix: Angle = -15 deg) {}\npub part Pair() {\n    p = Pinion()\n    w = Wheel()\n    join w on p { mesh = true }\n}\n";
    let (code, stdout, stderr, _) = run("pair.arcl", ok, &["show", "pair.arcl", "--ports", "--json"]);
    assert_eq!(code, EXIT_OK, "out={stdout}\nerr={stderr}");
    assert!(stdout.contains("\"powergraph\":{\"schema\":\"arc.powergraph.0.1.0\""), "{stdout}");

    let lib = "pub part NeedsInput(d: Length) {\n    require d > 50 mm, \"too thin\"\n}\n";
    let (code, stdout, stderr, ms) = run("lib.arcl", lib, &["check", "lib.arcl", "--json"]);
    assert_eq!(code, EXIT_OK, "out={stdout}\nerr={stderr}");
    assert!(ms < 200, "expected <200ms, got {ms}ms");
    assert!(stdout.contains("\"rules_run\":false"), "{stdout}");
}
