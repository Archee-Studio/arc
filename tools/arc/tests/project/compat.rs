use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use arc_syntax::{ArcVersion, SUPPORTED_MAX, SUPPORTED_MIN, Source, format, parse};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixture(name: &str) -> PathBuf {
    root().join("tests/compat/v0_1").join(name)
}

fn arc(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn output_text(done: &Output) -> String {
    let bytes = [done.stdout.as_slice(), done.stderr.as_slice()].concat();
    String::from_utf8(bytes).unwrap()
}

fn write_file(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, text).unwrap();
    path
}

#[test]
fn frozen_v0_1_fixtures_are_tidy_and_tagged() {
    for name in ["collar.arcl", "mount.arcl", "shop.arql"] {
        let path = fixture(name);
        let text = fs::read_to_string(&path).unwrap();
        let source = Source::new(name, text.clone());
        let (file, reports) = parse(&source);
        assert!(reports.is_empty(), "{name}: {reports:?}");
        assert_eq!(file.version, Some(ArcVersion::new(0, 1, 0)), "{name}");
        assert_eq!(text, format(&source), "{name}");
    }
}

#[test]
fn frozen_v0_1_part_assembly_and_rules_verify_and_render() {
    let tmp = tempfile::tempdir().unwrap();
    let base = root();
    let collar = fixture("collar.arcl");
    let mount = fixture("mount.arcl");
    let shop = fixture("shop.arql");

    let verify_collar = arc(&base, &["verify", collar.to_str().unwrap()]);
    assert!(
        verify_collar.status.success(),
        "{}",
        output_text(&verify_collar)
    );

    let verify_mount = arc(
        &base,
        &["verify", mount.to_str().unwrap(), shop.to_str().unwrap()],
    );
    assert!(
        verify_mount.status.success(),
        "{}",
        output_text(&verify_mount)
    );

    for target in [collar, mount] {
        let stem = target.file_stem().unwrap().to_str().unwrap();
        for kind in ["svg", "dxf", "dwg"] {
            let out = tmp.path().join(format!("{stem}.{kind}"));
            let done = arc(
                &base,
                &[
                    "render",
                    target.to_str().unwrap(),
                    "--to",
                    kind,
                    "-o",
                    out.to_str().unwrap(),
                ],
            );
            assert!(
                done.status.success(),
                "{stem}.{kind}: {}",
                output_text(&done)
            );
            assert!(
                fs::read(&out).unwrap().len() > 2000,
                "{stem}.{kind} is unexpectedly small"
            );
        }
    }
}

#[test]
fn v0_2_assembly_uses_v0_1_library_and_rules() {
    let tmp = tempfile::tempdir().unwrap();
    let collar_text = fs::read_to_string(fixture("collar.arcl")).unwrap();
    let collar_path = write_file(tmp.path(), "collar.arcl", &collar_text);
    let (collar_file, collar_reports) = parse(&Source::new("collar.arcl", collar_text));
    assert!(collar_reports.is_empty(), "{collar_reports:?}");
    assert_eq!(collar_file.version, Some(ArcVersion::new(0, 1, 0)));

    let assembly_text = r#"arc 0.2.0

use ./collar

part bridge {
  in span = 90 mm
  in thick = 10 mm

  plate = block { length = span, width = span, height = thick }
  bore = cylinder { d = 40 mm, length = thick, cut = true }
  hub = collar { d = 48 mm, bore = 40 mm }
  join bore in plate.top { centred = true }
  join hub on plate.top { centred = true }

  check span > hub.d, "plate must be wider than the collar"
}
"#;
    let assembly_path = write_file(tmp.path(), "bridge.arcl", assembly_text);
    let (assembly_file, assembly_reports) = parse(&Source::new("bridge.arcl", assembly_text));
    assert!(assembly_reports.is_empty(), "{assembly_reports:?}");
    assert_eq!(assembly_file.version, Some(ArcVersion::new(0, 2, 0)));

    let rule_v0_2 = r#"arc 0.2.0

rule bridge_span_margin {
  for b in bridge
  check b.span - b.hub.d >= 20 mm
  say "leave room around the collar"
}
"#;
    let rule_path = write_file(tmp.path(), "bridge.arql", rule_v0_2);
    let shop_path = fixture("shop.arql");

    let done = arc(
        tmp.path(),
        &[
            "verify",
            assembly_path.to_str().unwrap(),
            shop_path.to_str().unwrap(),
            rule_path.to_str().unwrap(),
        ],
    );
    assert!(
        done.status.success(),
        "{} ({})",
        output_text(&done),
        collar_path.display()
    );

    let patch_text = assembly_text.replace("arc 0.2.0", "arc 0.1.5");
    let patch_path = write_file(tmp.path(), "bridge_patch.arcl", &patch_text);
    let patch_done = arc(tmp.path(), &["verify", patch_path.to_str().unwrap()]);
    assert!(patch_done.status.success(), "{}", output_text(&patch_done));
}

#[test]
fn newer_and_unsupported_versions_are_rejected_with_actionable_diagnostics() {
    let tmp = tempfile::tempdir().unwrap();
    let max_text = SUPPORTED_MAX.to_string();
    let min_text = SUPPORTED_MIN.to_string();

    for version in ["0.2.1", "0.99.0", "1.0.0"] {
        let part_path = write_file(
            tmp.path(),
            &format!("future_{version}.arcl"),
            &format!(
                "arc {version}\n\npart future {{\n  a = block {{ length = 10 mm, width = 10 mm, height = 10 mm }}\n}}\n"
            ),
        );
        let done = arc(tmp.path(), &["verify", part_path.to_str().unwrap()]);
        assert!(!done.status.success(), "{version} should fail");
        let text = output_text(&done);
        assert!(text.contains(version), "{version}: {text}");
        assert!(text.contains(&max_text), "{version}: {text}");
        assert!(text.contains("upgrade"), "{version}: {text}");
    }

    let ok_part = write_file(
        tmp.path(),
        "ok.arcl",
        "arc 0.1.0\n\npart ok {\n  a = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\n",
    );
    let future_rule = write_file(
        tmp.path(),
        "future.arql",
        "arc 0.99.0\n\nrule future_check {\n  for o in ok\n  check o.a.length > 1 mm\n  say \"future\"\n}\n",
    );
    let done = arc(
        tmp.path(),
        &[
            "verify",
            ok_part.to_str().unwrap(),
            future_rule.to_str().unwrap(),
        ],
    );
    assert!(!done.status.success(), "future rule should fail");
    let text = output_text(&done);
    assert!(text.contains("0.99.0"), "{text}");
    assert!(text.contains(&max_text), "{text}");
    assert!(text.contains("upgrade"), "{text}");

    let old_part = write_file(
        tmp.path(),
        "old.arcl",
        "arc 0.0.1\n\npart old {\n  a = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\n",
    );
    let old_done = arc(tmp.path(), &["verify", old_part.to_str().unwrap()]);
    assert!(!old_done.status.success(), "0.0.1 should fail");
    let old_text = output_text(&old_done);
    assert!(old_text.contains("0.0.1"), "{old_text}");
    assert!(old_text.contains(&min_text), "{old_text}");
}
