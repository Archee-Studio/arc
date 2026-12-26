use std::fs;
use std::path::PathBuf;

use super::{Mode, test_paths};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("arc_doctest_unit_{name}_{}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn doctest_parses_verifies_and_respects_tags() {
    let dir = temp_dir("fixture");
    let md = dir.join("sample.md");
    let content = "\
# Sample

```arcl
arc 0.2.0
part ok_block(d = 20 mm) {
  body = cylinder { d = d, length = 30 mm }
}
```

```arcl ignore
arc 0.2.0
part ignored_bad {
  = ???
}
```

```arcl no_run
arc 0.2.0
part parse_only {
  body = cylinder { d = 10 mm, length = 20 mm }
  check 1 mm > 2 mm, \"skipped when no_run\"
}
```

```arc
arc 0.2.0
part broken {
  body = cylinder { d = 10 mm,
}
```
";
    fs::write(&md, content).unwrap();
    let summary = test_paths(&[md.to_string_lossy().into_owned()], Mode::Verify).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert_eq!(summary.passed, 2, "{summary:?}");
    assert_eq!(summary.ignored, 1, "{summary:?}");
    assert_eq!(summary.failed, 1, "{summary:?}");
    assert_eq!(summary.failures[0].line, 25, "{summary:?}");
    assert!(
        summary.failures[0].file.ends_with("sample.md"),
        "{summary:?}"
    );
}

#[test]
fn doctest_passes_on_real_quick_md() {
    let quick = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide/quick.md");
    let summary = test_paths(&[quick.to_string_lossy().into_owned()], Mode::Verify).unwrap();
    assert_eq!(summary.failed, 0, "{summary:?}");
    assert!(summary.passed >= 1, "{summary:?}");
}
