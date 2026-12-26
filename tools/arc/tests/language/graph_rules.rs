use arc::{Design, Record, Source};
use arc_design::{Library, WorldFrame, design as build_design};
use arc_rules::{CompiledRules, judge, judge_compiled};

fn compile(name: &str, text: &str) -> Result<Design, Vec<String>> {
    let file = format!("{name}.arcl");
    let lib = Library::load(&file, &|path| (path == file).then(|| text.to_owned()))
        .map_err(|reports| reports.into_iter().map(|r| r.message).collect::<Vec<_>>())?;
    let (design, _) = build_design(&lib, None)
        .map_err(|reports| reports.into_iter().map(|r| r.message).collect::<Vec<_>>())?;
    Ok(design)
}

fn near(a: [f64; 3], b: [f64; 3], eps: f64) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= eps)
}

#[test]
fn count_beside_list_in_at_or_across_is_rejected() {
    let cases = [
        (
            "at_scalar",
            "arc 0.1.0\n\npart p {\n  base = block { length = 120 mm, width = 60 mm, height = 10 mm }\n  pin = cylinder { d = 6 mm, length = 10 mm }\n  join pin on base.end { at = [10 mm, 20 mm], count = 4 }\n}\n",
        ),
        (
            "across_scalar",
            "arc 0.1.0\n\npart p {\n  base = block { length = 120 mm, width = 60 mm, height = 10 mm }\n  pin = cylinder { d = 6 mm, length = 10 mm }\n  join pin on base.end { across = [10 mm, 20 mm], count = 3 }\n}\n",
        ),
        (
            "count_before_list",
            "arc 0.1.0\n\npart p {\n  base = block { length = 120 mm, width = 60 mm, height = 10 mm }\n  pin = cylinder { d = 6 mm, length = 10 mm }\n  join pin on base.end { count = 4, at = [10 mm, 20 mm] }\n}\n",
        ),
        (
            "at_with_count_list",
            "arc 0.1.0\n\npart p {\n  base = block { length = 120 mm, width = 60 mm, height = 10 mm }\n  pin = cylinder { d = 6 mm, length = 10 mm }\n  join pin on base.end { at = [10 mm, 20 mm], count = [2, 2] }\n}\n",
        ),
        (
            "count_list_before_across",
            "arc 0.1.0\n\npart p {\n  base = block { length = 120 mm, width = 60 mm, height = 10 mm }\n  pin = cylinder { d = 6 mm, length = 10 mm }\n  join pin on base.end { count = [2, 2], across = [10 mm, 20 mm] }\n}\n",
        ),
    ];
    for (name, text) in cases {
        let err = compile(name, text).expect_err(name);
        assert!(
            err.iter()
                .any(|msg| msg == "list in `at`/`across` already copies — remove `count`"),
            "{name}: {err:?}"
        );
    }
}

#[test]
fn count_one_with_list_and_pitch_with_count_still_compile() {
    let toggle = "arc 0.1.0\n\npart p {\n  base = block { length = 120 mm, width = 60 mm, height = 10 mm }\n  pin = cylinder { d = 6 mm, length = 10 mm }\n  join pin on base.end { at = [10 mm, 20 mm], count = 1 }\n}\n";
    let design = compile("toggle", toggle).expect("count = 1 toggle compiles");
    let pin = design.root.find("pin").expect("pin exists");
    assert_eq!(pin.poses.len(), 2);

    let grid = "arc 0.1.0\n\npart p {\n  base = block { length = 160 mm, width = 100 mm, height = 12 mm }\n  pin = cylinder { d = 8 mm, length = 12 mm, cut = true }\n  join pin in base.top { pitch = [30 mm, 40 mm], count = [4, 2] }\n}\n";
    let design = compile("grid", grid).expect("pitch + count grid compiles");
    let pin = design.root.find("pin").expect("pin exists");
    assert_eq!(pin.poses.len(), 8);

    let row = "arc 0.1.0\n\npart p {\n  base = block { length = 260 mm, width = 60 mm, height = 12 mm }\n  pin = cylinder { d = 8 mm, length = 12 mm, cut = true }\n  join pin in base.top { pitch = [70 mm, 0 mm], count = 4, centred = true }\n}\n";
    let design = compile("row", row).expect("pitch + count row compiles");
    let pin = design.root.find("pin").expect("pin exists");
    assert_eq!(pin.poses.len(), 4);
}

#[test]
fn node_world_frame_tracks_nested_joins() {
    let text = "\
arc 0.1.0

part sub {
  plate = block { length = 40 mm, width = 20 mm, height = 10 mm }
  peg = cylinder { d = 8 mm, length = 20 mm }
  join peg on plate.top { centred = true }
}

part root {
  base = block { length = 100 mm, width = 60 mm, height = 12 mm }
  unit = sub {}
  join unit on base.top { left = 10 mm, front = 5 mm }
}
";
    let design = compile("frames", text).expect("nested design compiles");
    let root_frame = design.root.world_frame().expect("root frame");
    assert_eq!(
        root_frame,
        WorldFrame {
            origin: [0.0, 0.0, 0.0],
            u: [1.0, 0.0, 0.0],
            v: [0.0, 1.0, 0.0],
            normal: [0.0, 0.0, 1.0],
        }
    );

    let base = design.root.find("base").expect("base");
    let unit = design.root.find("unit").expect("unit");
    let peg = design.root.find("unit.peg").expect("unit.peg");
    let base_frame = base.world_frame().expect("base frame");
    let unit_frame = unit.world_frame().expect("unit frame");
    let peg_frame = peg.world_frame().expect("peg frame");

    assert!(near(base_frame.normal, [0.0, 0.0, 1.0], 1e-6));
    assert!(near(unit_frame.origin, [10.0, -15.0, 11.0], 1e-6));
    assert!(near(unit_frame.normal, [0.0, 0.0, 1.0], 1e-6));
    assert!(near(peg_frame.origin, [30.0, -15.0, 16.0], 1e-6));
    assert!(near(peg_frame.u, [0.0, 0.0, 1.0], 1e-6));
    let expected = unit
        .poses
        .first()
        .expect("unit pose")
        .then(peg.poses.first().expect("peg pose"));
    assert_eq!(peg_frame, WorldFrame::from_pose(&expected));
}

#[test]
fn role_and_graph_rules_catch_unsupported_rotor_and_pass_when_fixed() {
    let rules_text = "\
arc 0.1.0

rule rotor_needs_two_supports {
  for r in solid
  where r.role == \"rotor\"
  check count(r.touches) >= 2
  say \"rotor needs at least two supports\"
}

rule rotor_touches_each_support {
  for r in solid, s1 in solid, s2 in solid
  where r.role == \"rotor\" and s1.role == \"support\" and s2.role == \"support\"
  check has(r.touches, s1.path) and has(r.touches, s2.path)
  say \"rotor must touch both support nodes\"
}

rule rotor_is_joined {
  for r in solid
  where r.has_role and r.role == \"rotor\"
  check count(r.joined_to) == 1 and has(r.joined_to, \"asm.s1\")
  say \"rotor must join onto primary support\"
}
";
    let bad = "\
arc 0.1.0

part asm {
  s1 = block { length = 20 mm, width = 20 mm, height = 10 mm, role = \"support\" }
  s2 = block { length = 20 mm, width = 20 mm, height = 10 mm, role = \"support\" }
  rotor = cylinder { d = 10 mm, length = 40 mm, role = \"rotor\" }
  join rotor on s1.top { centred = true }
  join s2 on s1.right { centred = true }
}
";
    let good = "\
arc 0.1.0

part asm {
  s1 = block { length = 20 mm, width = 20 mm, height = 10 mm, role = \"support\" }
  s2 = block { length = 20 mm, width = 20 mm, height = 10 mm, role = \"support\" }
  rotor = cylinder { d = 10 mm, length = 40 mm, role = \"rotor\" }
  join rotor on s1.top { centred = true }
  join s2 on rotor.end { centred = true }
}
";
    let src = Source::new("graph.arql", rules_text);
    let compiled = CompiledRules::parse(&src);

    let bad_design = compile("bad_rotor", bad).expect("bad rotor compiles");
    let bad_judgement = judge_compiled(&compiled, &bad_design).expect("rules run");
    assert_eq!(bad_judgement, judge(&bad_design, &src).expect("judge runs"));
    let count_verdict = bad_judgement
        .verdicts
        .iter()
        .find(|v| v.rule == "rotor_needs_two_supports")
        .expect("count verdict");
    assert!(!count_verdict.pass);
    assert!(
        bad_judgement
            .verdicts
            .iter()
            .any(|v| v.rule == "rotor_touches_each_support" && !v.pass)
    );
    assert!(
        bad_judgement
            .verdicts
            .iter()
            .any(|v| v.rule == "rotor_is_joined" && v.pass)
    );

    let good_design = compile("good_rotor", good).expect("good rotor compiles");
    let good_judgement = judge_compiled(&compiled, &good_design).expect("rules run");
    assert!(good_judgement.verdicts.iter().all(|v| v.pass));
    assert!(good_judgement.idle.is_empty());
}

#[test]
fn clamp_rule_and_part_role_override_work() {
    let rules_text = "\
arc 0.1.0

rule clamp_meets_anchor {
  for c in part, a in solid
  where c.role == \"clamp\" and (a.role == \"nut\" or a.role == \"thread\")
  check has(c.touches, a.path)
  say \"clamp must touch its nut or thread\"
}

rule unset_role_is_empty {
  for p in part
  where not p.has_role
  check p.role == \"\"
  say \"unset role reads as empty string\"
}
";
    let bad = "\
arc 0.1.0

part holder {
  role = \"frame\"
  body = block { length = 20 mm, width = 20 mm, height = 10 mm }
}

part asm {
  frame = block { length = 40 mm, width = 40 mm, height = 10 mm }
  grip = holder { role = \"clamp\" }
  anchor = block { length = 10 mm, width = 10 mm, height = 12 mm, role = \"nut\" }
  join grip on frame.top { left = 0 mm, front = 0 mm }
  join anchor on frame.top { right = 0 mm, back = 0 mm }
}
";
    let good = "\
arc 0.1.0

part holder {
  role = \"frame\"
  body = block { length = 20 mm, width = 20 mm, height = 10 mm }
}

part asm {
  frame = block { length = 40 mm, width = 40 mm, height = 10 mm }
  grip = holder { role = \"clamp\" }
  anchor = block { length = 10 mm, width = 10 mm, height = 12 mm, role = \"nut\" }
  join grip on frame.top { left = 0 mm, front = 0 mm }
  join anchor on grip.top { centred = true }
}
";
    let src = Source::new("clamp.arql", rules_text);
    let compiled = CompiledRules::parse(&src);

    let bad_design = compile("bad_clamp", bad).expect("bad clamp compiles");
    let grip = bad_design.root.find("grip").expect("grip");
    assert_eq!(grip.role.as_deref(), Some("clamp"));
    let bad_out = judge_compiled(&compiled, &bad_design).expect("rules run");
    assert!(
        bad_out
            .verdicts
            .iter()
            .any(|v| v.rule == "clamp_meets_anchor" && !v.pass)
    );
    assert!(
        bad_out
            .verdicts
            .iter()
            .filter(|v| v.rule == "unset_role_is_empty")
            .all(|v| v.pass)
    );

    let good_design = compile("good_clamp", good).expect("good clamp compiles");
    let good_out = judge_compiled(&compiled, &good_design).expect("rules run");
    assert!(good_out.verdicts.iter().all(|v| v.pass));
    assert!(good_out.idle.is_empty());
}

#[test]
fn non_text_role_and_failed_rule_reads_are_handled() {
    let bad_role = "arc 0.1.0\n\npart p {\n  b = block { length = 10 mm, width = 10 mm, height = 10 mm, role = 42 }\n}\n";
    let err = compile("bad_role", bad_role).expect_err("non-text role rejected");
    assert!(
        err.iter().any(|msg| msg.contains("`role` needs text")),
        "{err:?}"
    );

    let text = "arc 0.1.0\n\npart p {\n  in span = 12 mm\n  b = block { length = span, width = 20 mm, height = 10 mm }\n}\n";
    let record = Record {
        files: [("p.arcl".to_owned(), text.to_owned())].into(),
        ..Record::default()
    };
    let design = record.design("p.arcl", None).expect("design compiles");
    let src = Source::new(
        "span.arql",
        "arc 0.1.0\n\nrule wide_enough {\n  for b in block\n  check b.length >= 20 mm\n  say \"too narrow\"\n}\n",
    );
    let compiled = CompiledRules::parse(&src);
    let out = judge_compiled(&compiled, &design).expect("rules run");
    let verdict = out.verdicts.first().expect("verdict");
    assert!(!verdict.pass);
    assert!(verdict.reads.contains(&"p.b.length".to_owned()));
    assert!(verdict.margin.is_some());
    assert!(verdict.gap.is_some());
}
