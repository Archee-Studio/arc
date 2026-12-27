use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

fn run_arc(args: &[&str], xdg_cache: &Path, arc_cache: Option<&str>) -> (String, Duration) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_arc"));
    cmd.args(args).env("XDG_CACHE_HOME", xdg_cache);
    match arc_cache {
        Some(value) => {
            cmd.env("ARC_CACHE", value);
        }
        None => {
            cmd.env_remove("ARC_CACHE");
        }
    }
    let started = Instant::now();
    let out = cmd.output().expect("run arc binary");
    let elapsed = started.elapsed();
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "arc {args:?} failed:\n{combined}");
    (combined, elapsed)
}

fn cbor_count(dir: &Path) -> usize {
    if !dir.is_dir() {
        return 0;
    }
    fs::read_dir(dir)
        .expect("read cache dir")
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "cbor"))
        .count()
}

fn write_file(path: &Path, text: &str) {
    fs::write(path, text).expect("write fixture file");
}

fn render_dir(xdg: &Path) -> PathBuf {
    xdg.join("arc").join("render")
}

#[test]
fn render_cache_returns_byte_identical_outputs_and_invalidates_on_edit() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let xdg = tmp.path().join("cache");
    let out1 = tmp.path().join("out1");
    let out2 = tmp.path().join("out2");
    let out3 = tmp.path().join("out3");
    fs::create_dir_all(&out1).expect("out1");
    fs::create_dir_all(&out2).expect("out2");
    fs::create_dir_all(&out3).expect("out3");

    let design = tmp.path().join("pair.arcl");
    let base_src = r#"arc 0.1.0

part pair {
  a = block { length = 40 mm, width = 20 mm, height = 10 mm }
  b = cylinder { d = 16 mm, length = 30 mm }
  join b on a.top
}
"#;
    write_file(&design, base_src);
    let design_str = design.to_str().expect("design path");
    let out1_str = out1.to_str().expect("out1 path");
    let out2_str = out2.to_str().expect("out2 path");
    let out3_str = out3.to_str().expect("out3 path");

    let (stdout1, cold) = run_arc(
        &[
            "render", design_str, "--to", "dxf", "--to", "pdf", "--to", "png", "--out", out1_str,
        ],
        &xdg,
        None,
    );
    let count_after_cold = cbor_count(&render_dir(&xdg));
    assert_eq!(count_after_cold, 3);

    let (stdout2, warm) = run_arc(
        &[
            "render", design_str, "--to", "dxf", "--to", "pdf", "--to", "png", "--out", out2_str,
        ],
        &xdg,
        None,
    );
    assert_eq!(cbor_count(&render_dir(&xdg)), count_after_cold);
    assert_eq!(
        stdout1.replace(&*arc_syntax::slashed(out1_str), "<OUT>"),
        stdout2.replace(&*arc_syntax::slashed(out2_str), "<OUT>")
    );

    for ext in ["dxf", "pdf", "png"] {
        let name = format!("pair.{ext}");
        let b1 = fs::read(out1.join(&name)).expect("read out1");
        let b2 = fs::read(out2.join(&name)).expect("read out2");
        assert_eq!(b1, b2, "{name} bytes must match on cache hit");
    }

    eprintln!("render_cache timing: cold={cold:?} warm={warm:?}");

    let edited_src = base_src.replace("length = 40 mm", "length = 55 mm");
    write_file(&design, &edited_src);
    run_arc(
        &[
            "render", design_str, "--to", "dxf", "--to", "pdf", "--to", "png", "--out", out3_str,
        ],
        &xdg,
        None,
    );
    assert_eq!(cbor_count(&render_dir(&xdg)), 6);

    for ext in ["dxf", "pdf", "png"] {
        let name = format!("pair.{ext}");
        let b1 = fs::read(out1.join(&name)).expect("read out1");
        let b3 = fs::read(out3.join(&name)).expect("read out3");
        assert_ne!(b1, b3, "{name} bytes must change after dimension edit");
    }
}

#[test]
fn render_parts_cache_reuses_unchanged_parts_when_one_part_changes() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let xdg = tmp.path().join("cache");
    let out1 = tmp.path().join("out1");
    let out2 = tmp.path().join("out2");
    fs::create_dir_all(&out1).expect("out1");
    fs::create_dir_all(&out2).expect("out2");

    let alpha = tmp.path().join("alpha.arcl");
    let beta = tmp.path().join("beta.arcl");
    let asm = tmp.path().join("asm.arcl");

    write_file(
        &alpha,
        r#"arc 0.1.0

part alpha {
  name = "Alpha"
  body = block { length = 40 mm, width = 30 mm, height = 10 mm }
}
"#,
    );
    let beta_src = r#"arc 0.1.0

part beta {
  name = "Beta"
  body = cylinder { d = 20 mm, length = 30 mm }
}
"#;
    write_file(&beta, beta_src);
    write_file(
        &asm,
        r#"arc 0.1.0

use alpha
use beta

part asm {
  name = "Asm"
  a = alpha {}
  b = beta {}
  join b on a.body.top
}
"#,
    );

    let asm_str = asm.to_str().expect("asm path");
    let out1_str = out1.to_str().expect("out1 path");
    let out2_str = out2.to_str().expect("out2 path");

    run_arc(
        &[
            "render", asm_str, "--parts", "--to", "dxf", "--out", out1_str,
        ],
        &xdg,
        None,
    );
    let cache_dir = render_dir(&xdg);
    let count1 = cbor_count(&cache_dir);
    assert_eq!(count1, 3);

    write_file(&beta, &beta_src.replace("length = 30 mm", "length = 45 mm"));

    run_arc(
        &[
            "render", asm_str, "--parts", "--to", "dxf", "--out", out2_str,
        ],
        &xdg,
        None,
    );
    let count2 = cbor_count(&cache_dir);
    assert_eq!(count2, 5, "only assembly and part b should miss cache");

    let a1 = fs::read(out1.join("asm.a.dxf")).expect("read asm.a out1");
    let a2 = fs::read(out2.join("asm.a.dxf")).expect("read asm.a out2");
    assert_eq!(a1, a2, "unchanged part a bytes must match");

    let b1 = fs::read(out1.join("asm.b.dxf")).expect("read asm.b out1");
    let b2 = fs::read(out2.join("asm.b.dxf")).expect("read asm.b out2");
    assert_ne!(b1, b2, "mutated part b bytes must update");
}

#[test]
fn render_cache_respects_arc_cache_off() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let xdg = tmp.path().join("cache");
    let out = tmp.path().join("out");
    fs::create_dir_all(&out).expect("out");

    let design = tmp.path().join("single.arcl");
    write_file(
        &design,
        r#"arc 0.1.0

part single {
  body = block { length = 25 mm, width = 15 mm, height = 8 mm }
}
"#,
    );

    run_arc(
        &[
            "render",
            design.to_str().expect("design path"),
            "--to",
            "dxf",
            "--out",
            out.to_str().expect("out path"),
        ],
        &xdg,
        Some("off"),
    );

    assert_eq!(cbor_count(&render_dir(&xdg)), 0);
    assert_eq!(cbor_count(&xdg.join("arc").join("solve")), 0);
    assert!(!xdg.exists());
}

#[test]
fn a_part_is_drawn_again_only_when_something_it_is_made_of_changes() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let xdg = tmp.path().join("cache");
    let post = "arc 0.1.0\n\npart post {\n  in reach = 40 mm\n  body = cylinder { d = 12 mm, length = reach }\n}\n";
    let foot = "arc 0.1.0\n\npart foot {\n  in high = 9 mm\n  body = block { length = 60 mm, width = 50 mm, height = high }\n}\n";
    let cap =
        "arc 0.1.0\n\npart cap {\n  body = tube { d = 30 mm, bore = 20 mm, length = 6 mm }\n}\n";
    let stand = "arc 0.1.0\n\nuse post\nuse foot\nuse cap\n\npart stand {\n  foot = foot {}\n  post = post { reach = foot.high * 5 }\n  cap = cap {}\n  join post on foot.body.top\n  join cap on post.body.end\n}\n";
    for (name, text) in [
        ("post", post),
        ("foot", foot),
        ("cap", cap),
        ("stand", stand),
    ] {
        write_file(&tmp.path().join(format!("{name}.arcl")), text);
    }
    let file = tmp.path().join("stand.arcl");
    let out = tmp.path().join("out");
    fs::create_dir_all(&out).expect("out");
    let (file, out) = (file.to_str().expect("file"), out.to_str().expect("out"));
    let drawn = |to: &str| {
        let before = cbor_count(&render_dir(&xdg));
        run_arc(
            &["render", file, "--parts", "--to", to, "--out", out],
            &xdg,
            None,
        );
        cbor_count(&render_dir(&xdg)) - before
    };
    for to in ["dxf", "step"] {
        for (name, text) in [("cap", cap), ("foot", foot)] {
            write_file(&tmp.path().join(format!("{name}.arcl")), text);
        }
        assert_eq!(drawn(to), 4, "{to}");
        assert_eq!(drawn(to), 0, "{to}");
        write_file(&tmp.path().join("cap.arcl"), &cap.replace("6 mm", "8 mm"));
        assert_eq!(drawn(to), 2, "{to}: the stand and the cap");
        write_file(
            &tmp.path().join("foot.arcl"),
            &foot.replace("9 mm", "10 mm"),
        );
        assert_eq!(
            drawn(to),
            3,
            "{to}: the stand, the foot and the post it sizes"
        );
    }
}

#[test]
fn regression_a_copy_of_the_program_reuses_what_the_first_one_drew() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let xdg = tmp.path().join("cache");
    let design = tmp.path().join("single.arcl");
    write_file(
        &design,
        "arc 0.1.0\n\npart single {\n  body = block { length = 25 mm, width = 15 mm, height = 8 mm }\n}\n",
    );
    let first = Path::new(env!("CARGO_BIN_EXE_arc"));
    let copy = tmp.path().join(first.file_name().expect("program name"));
    fs::copy(first, &copy).expect("copy the program");
    let entries = |program: &Path| {
        let done = Command::new(program)
            .arg("render")
            .arg(&design)
            .env("XDG_CACHE_HOME", &xdg)
            .env_remove("ARC_CACHE")
            .output()
            .expect("run arc binary");
        assert!(done.status.success(), "{done:?}");
        cbor_count(&render_dir(&xdg))
    };
    assert_eq!(entries(first), 1);
    assert_eq!(entries(&copy), 1);
}
