use std::fs;
use std::path::{Path, PathBuf};

use super::{DEFAULT_MAX_WIDTH, FormatOptions, format, format_with};
use crate::parse::parse;
use crate::report::Source;

fn collect_arcl(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_arcl(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("arcl") {
            out.push(path);
        }
    }
}

#[test]
fn formatting_is_stable_and_keeps_comments() {
    let rough = "arc 0.1.0\nuse std / key\nuse ./foot\nuse ../foot\n\n\npart rod{\n\n // the body\na=cylinder{d=-3 mm+2*( b.d -1 mm ),length=[1,2]}\n\n}\n";
    let neat = "arc 0.1.0\nuse std/key\nuse ./foot\nuse ../foot\n\npart rod {\n  // the body\n  a = cylinder { d = -3 mm + 2 * (b.d - 1 mm), length = [1, 2] }\n}\n";
    let once = format(&Source::new("t.arcl", rough));
    assert_eq!(once, neat);
    assert_eq!(format(&Source::new("t.arcl", once)), neat);
}

#[test]
fn division_of_alphanumeric_vars_is_not_glued_as_fit() {
    let src = "arc 0.1.0\npart p {\n  r = a1/b2\n  s = x1/y2\n  t = H7/k6\n  u = @a1/b2\n}\n";
    let once = format(&Source::new("div.arcl", src));
    assert!(once.contains("r = a1 / b2"), "{once}");
    assert!(once.contains("s = x1 / y2"), "{once}");
    assert!(once.contains("t = H7 / k6"), "{once}");
    assert!(once.contains("u = @a1 / b2"), "{once}");
    assert_eq!(format(&Source::new("div.arcl", &once)), once);
}

#[test]
fn iso_fit_pairs_after_at_stay_glued() {
    let src = "arc 0.1.0\npart p {\n  a = d @ H7/k6\n  b = 40 mm @ H8/f7\n  c = d @ JS9/h9\n  e = d @ N9/h9\n  f = d @ H7 / k6\n}\n";
    let once = format(&Source::new("fit.arcl", src));
    assert!(once.contains("a = d @ H7/k6"), "{once}");
    assert!(once.contains("b = 40 mm @ H8/f7"), "{once}");
    assert!(once.contains("c = d @ JS9/h9"), "{once}");
    assert!(once.contains("e = d @ N9/h9"), "{once}");
    assert!(once.contains("f = d @ H7 / k6"), "{once}");
    assert_eq!(format(&Source::new("fit.arcl", &once)), once);
}

#[test]
fn medium_nested_bracket_brace_is_one_pass_idempotent() {
    let src = "arc 0.1.0\npart asm {\n  cad = { medium = [{ of = \"base.room\", kind = \"oil\", mode = \"bath\", high = -20 mm, low = -40 mm }] }\n}\n";
    let once = format_with(&Source::new("m.arcl", src), FormatOptions { max_width: 60 });
    assert!(!once.contains("[ {"), "{once}");
    assert!(once.contains("[{"), "{once}");
    let twice = format_with(
        &Source::new("m.arcl", &once),
        FormatOptions { max_width: 60 },
    );
    assert_eq!(once, twice);
}

#[test]
fn wraps_arrays_call_args_and_binary_expressions() {
    let array_src = "arc 0.1.0\npart p {\n  views = [\"front\", \"back\", \"left\", \"right\", \"top\", \"bottom\", \"section_front\"]\n}\n";
    let array_fmt = format_with(
        &Source::new("a.arcl", array_src),
        FormatOptions { max_width: 50 },
    );
    assert!(
        array_fmt.contains("views = [\n    \"front\","),
        "{array_fmt}"
    );
    assert!(array_fmt.contains("\"section_front\",\n  ]"), "{array_fmt}");
    assert_eq!(
        format_with(
            &Source::new("a.arcl", &array_fmt),
            FormatOptions { max_width: 50 }
        ),
        array_fmt
    );

    let call_src = "arc 0.1.0\npart p {\n  result = compute_value(first_dimension, second_dimension, third_dimension, fourth_dimension)\n}\n";
    let call_fmt = format_with(
        &Source::new("c.arcl", call_src),
        FormatOptions { max_width: 50 },
    );
    assert!(
        call_fmt.contains("compute_value(\n    first_dimension,"),
        "{call_fmt}"
    );
    assert!(call_fmt.contains("fourth_dimension,\n  )"), "{call_fmt}");
    assert_eq!(
        format_with(
            &Source::new("c.arcl", &call_fmt),
            FormatOptions { max_width: 50 }
        ),
        call_fmt
    );

    let bin_src = "arc 0.1.0\npart p {\n  total = alpha_length + beta_length + gamma_length + delta_length\n}\n";
    let bin_fmt = format_with(
        &Source::new("b.arcl", bin_src),
        FormatOptions { max_width: 40 },
    );
    assert!(bin_fmt.contains("alpha_length +\n"), "{bin_fmt}");
    assert!(bin_fmt.contains("    beta_length +\n"), "{bin_fmt}");
    assert_eq!(
        format_with(
            &Source::new("b.arcl", &bin_fmt),
            FormatOptions { max_width: 40 }
        ),
        bin_fmt
    );
    let (_, reports) = parse(&Source::new("b.arcl", &bin_fmt));
    assert!(reports.is_empty(), "{reports:?}\n{bin_fmt}");
}

#[test]
fn adds_consistent_trailing_commas_on_multiline_blocks() {
    let src = "arc 0.1.0\npart p {\n  rec = {\n    a = 1\n    b = 2\n  }\n  list = [\n    1,\n    2\n  ]\n  call = foo(\n    1,\n    2\n  )\n}\n";
    let options = FormatOptions {
        max_width: DEFAULT_MAX_WIDTH,
    };
    let once = format_with(&Source::new("tc.arcl", src), options);
    assert!(once.contains("a = 1,\n    b = 2,\n  }"), "{once}");
    assert!(once.contains("1,\n    2,\n  ]"), "{once}");
    assert!(once.contains("1,\n    2,\n  )"), "{once}");
    assert_eq!(format_with(&Source::new("tc.arcl", &once), options), once);
    let (_, reports) = parse(&Source::new("tc.arcl", &once));
    assert!(reports.is_empty(), "{reports:?}\n{once}");
}

#[test]
fn default_format_keeps_lines_as_written() {
    let long = (0..80)
        .map(|n| format!("v{n}"))
        .collect::<Vec<_>>()
        .join(" + ");
    let src = format!(
        "arc 0.1.0\npart p {{\n  rec = {{\n    a = 1\n    b = 2\n  }}\n  list = [\n    1,\n    2\n  ]\n  total = {long}\n}}\n"
    );
    assert_eq!(format(&Source::new("d.arcl", &src)), src);
}

#[test]
fn collapses_blank_lines_and_keeps_inline_comments_when_wrapping() {
    let src = "arc 0.1.0\n\n\n\npart p {\n  a = 1\n\n\n  b = 2\n  body = cylinder { d = 120 mm, length = 240 mm, start_chamfer = 2 mm, end_chamfer = 2 mm } // main body\n}\n\n\npart q {\n  x = 1\n}\n";
    let once = format_with(
        &Source::new("bc.arcl", src),
        FormatOptions { max_width: 60 },
    );
    assert!(!once.contains("\n\n\n"), "{once}");
    assert!(once.contains("a = 1\n\n  b = 2"), "{once}");
    assert!(once.contains("}\n\npart q {"), "{once}");
    assert!(once.contains("body = cylinder { // main body\n"), "{once}");
    assert_eq!(
        format_with(
            &Source::new("bc.arcl", &once),
            FormatOptions { max_width: 60 }
        ),
        once
    );
}

#[test]
fn corpus_std_and_examples_are_one_pass_idempotent() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for folder in ["std/parts", "std/robots", "tools/arc/tests/parts"] {
        collect_arcl(&base.join(folder), &mut files);
    }
    files.sort();
    assert!(
        files.len() >= 100,
        "expected >= 100 corpus files, got {}",
        files.len()
    );
    let mut failures = Vec::new();
    for path in &files {
        let text = fs::read_to_string(path).unwrap();
        let name = path.to_string_lossy();
        let once = format(&Source::new(name.as_ref(), &text));
        let twice = format(&Source::new(name.as_ref(), &once));
        if once != twice {
            let line_diff = once
                .lines()
                .zip(twice.lines())
                .enumerate()
                .find(|(_, (a, b))| a != b)
                .map(|(i, (a, b))| format!("line {}:\n  1: {a}\n  2: {b}", i + 1))
                .unwrap_or_else(|| format!("len {} vs {}", once.len(), twice.len()));
            failures.push(format!("not 1-pass idempotent: {name}\n{line_diff}"));
        }
        let (_, orig_reports) = parse(&Source::new(name.as_ref(), &text));
        if orig_reports.is_empty() {
            let (_, fmt_reports) = parse(&Source::new(name.as_ref(), &once));
            if !fmt_reports.is_empty() {
                failures.push(format!(
                    "formatter broke parsing for {name}: {fmt_reports:?}"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} corpus failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn formats_part_header_params_seal_destruct_and_top_level_consts() {
    let input = "\
arc 0.2.0
export let worm_z = 250 mm
seal a_w = 315 mm
part plain_sleeve(item_name: text, bore: length, mat = \"GX15\") {
  seal fixed_gap = 2 mm
  let { d, outside: brg_od } = brg
  od = bore + 2 * fixed_gap
}
part tall(
  wall: length = 10 mm,
  inner_width = 214 mm,
  body_width = inner_width + 2 * wall,
) {
  check body_width > inner_width
}
";
    let once = format(&Source::new("vars.arcl", input));
    let twice = format(&Source::new("vars.arcl", once.clone()));
    assert_eq!(once, twice, "format must be idempotent:\n{once}");
    let (_, reports) = crate::parse(&Source::new("vars.arcl", once.clone()));
    assert!(
        reports.is_empty(),
        "formatted output must parse cleanly: {reports:?}\n{once}"
    );
}

#[test]
fn format_with_preserves_multiline_comp_and_if_branches() {
    let comp_src = "arc 0.2.0\npart p {\n  xs = [x * 2\n    for x in 0..5\n  ]\n}\n";
    let comp_fmt = format_with(
        &Source::new("comp.arcl", comp_src),
        FormatOptions { max_width: 80 },
    );
    assert!(!comp_fmt.contains("x * 2,"), "{comp_fmt}");
    let (_, reports) = parse(&Source::new("comp.arcl", &comp_fmt));
    assert!(reports.is_empty(), "{reports:?}\n{comp_fmt}");
    assert_eq!(
        format_with(
            &Source::new("comp.arcl", &comp_fmt),
            FormatOptions { max_width: 80 }
        ),
        comp_fmt
    );

    let if_src = "arc 0.2.0\npart p {\n  in x = 1 mm\n  y = if x > 0 mm {\n    1 mm\n  } else {\n    2 mm\n  }\n}\n";
    let if_fmt = format_with(
        &Source::new("if.arcl", if_src),
        FormatOptions { max_width: 80 },
    );
    assert!(!if_fmt.contains("1 mm,"), "{if_fmt}");
    assert!(!if_fmt.contains("2 mm,"), "{if_fmt}");
    let (_, reports) = parse(&Source::new("if.arcl", &if_fmt));
    assert!(reports.is_empty(), "{reports:?}\n{if_fmt}");
    assert_eq!(
        format_with(
            &Source::new("if.arcl", &if_fmt),
            FormatOptions { max_width: 80 }
        ),
        if_fmt
    );
}

#[test]
fn format_with_classifies_enum_spec_and_export_seal_correctly() {
    let enum_src = "arc 0.2.0\nenum Mode {\n  Fast\n  Quiet\n}\n";
    let enum_fmt = format_with(
        &Source::new("enum.arcl", enum_src),
        FormatOptions { max_width: 80 },
    );
    assert!(!enum_fmt.contains("Fast,"), "{enum_fmt}");
    assert!(!enum_fmt.contains("Quiet,"), "{enum_fmt}");

    let spec_src = "arc 0.2.0\nspec Shaft {\n  d: length\n  len: length\n}\n";
    let spec_fmt = format_with(
        &Source::new("spec.arcl", spec_src),
        FormatOptions { max_width: 80 },
    );
    assert!(!spec_fmt.contains("d: length,"), "{spec_fmt}");

    let seal_src =
        "arc 0.2.0\nexport seal CFG = { width = 10 mm, height = 20 mm, depth = 30 mm }\n";
    let seal_fmt = format_with(
        &Source::new("seal.arcl", seal_src),
        FormatOptions { max_width: 40 },
    );
    assert!(seal_fmt.contains('\n'), "expected wrap:\n{seal_fmt}");
    assert!(seal_fmt.contains("width = 10 mm,"), "{seal_fmt}");
}
