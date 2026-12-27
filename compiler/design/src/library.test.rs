use super::{Library, Parsed, wanted};
use std::collections::HashMap;
use std::fmt::Write as _;

fn order(
    edges: usize,
    at: usize,
    stack: &mut Vec<usize>,
    finished: &mut Vec<usize>,
    cycles: &mut Vec<(usize, usize)>,
) {
    stack.push(at);
    for to in 0..3 {
        if edges & (1 << (3 * at + to)) == 0 || finished.contains(&to) {
            continue;
        }
        if stack.contains(&to) {
            cycles.push((at, to));
        } else {
            order(edges, to, stack, finished, cycles);
        }
    }
    stack.pop();
    finished.push(at);
}

#[test]
fn every_three_file_graph_preserves_order_and_cycle_diagnostics() {
    let paths = ["p0.arcl", "p1.arcl", "p2.arcl"];
    let mut tested = 0;
    for edges in 0..512 {
        let mut finished = Vec::new();
        let mut cycles = Vec::new();
        order(edges, 0, &mut Vec::new(), &mut finished, &mut cycles);
        let (library, reports) = Library::open(paths[0], &|name| {
            let at = paths.iter().position(|p| *p == name)?;
            let mut text = String::from("arc 0.1.0\n");
            for to in 0..3 {
                if edges & (1 << (3 * at + to)) != 0 {
                    writeln!(text, "use p{to}").unwrap();
                }
            }
            writeln!(text, "part p{at} {{}}").unwrap();
            Some(Parsed::new(name, text))
        });
        let names: Vec<_> = library
            .files
            .iter()
            .map(|f| f.source.name.as_str())
            .collect();
        assert_eq!(
            names,
            finished.iter().map(|i| paths[*i]).collect::<Vec<_>>(),
            "{edges}"
        );
        assert_eq!(reports.len(), cycles.len(), "{edges} {reports:?}");
        for (report, (from, to)) in reports.iter().zip(cycles) {
            assert_eq!(report.file, paths[from]);
            assert!(
                report
                    .message
                    .starts_with(&format!("`{}` uses this file too: ", paths[to])),
                "{}",
                report.message
            );
            assert!(
                report.message.contains(&format!(" -> {}", paths[to])),
                "{}",
                report.message
            );
        }
        tested += 1;
    }
    assert_eq!(tested, 512);
}

#[test]
fn implicit_parts_respect_local_shadowing_and_first_use() {
    let mut tested = 0;
    let choices = [
        "x = bolt",
        "x = nut",
        "x = bolt {}",
        "bolt = bolt",
        "let bolt = 1",
        "x = missing",
    ];
    for a in choices {
        for b in choices {
            for c in choices {
                let text = format!(
                    "arc 0.1.0\npart shaft {{\n{a}\n{}\n{}\n}}\n",
                    b.replacen("x =", "y =", 1),
                    c.replacen("x =", "z =", 1)
                );
                let parsed = Parsed::new("shaft.arcl", text);
                let rows = [a, b, c];
                let declarations = rows
                    .iter()
                    .filter(|row| matches!(**row, "let bolt = 1" | "bolt = bolt"))
                    .count();
                let shadow = declarations > 0;
                assert_eq!(
                    parsed.reports.len(),
                    declarations.saturating_sub(1),
                    "{rows:?} {:?}",
                    parsed.reports
                );
                assert!(
                    parsed
                        .reports
                        .iter()
                        .all(|r| r.message == "`bolt` is given twice in this part")
                );
                for visible in [false, true] {
                    let mut sees = HashMap::new();
                    if visible {
                        sees.insert("bolt".into(), (0, 0));
                    }
                    let mut expected = Vec::new();
                    for row in rows {
                        let name = match row {
                            "x = nut" => "nut",
                            "x = bolt" if !shadow && !visible => "bolt",
                            "x = bolt {}" | "bolt = bolt" if !visible => "bolt",
                            _ => continue,
                        };
                        if !expected.contains(&name) {
                            expected.push(name);
                        }
                    }
                    let found = wanted(&parsed.file, &sees);
                    assert_eq!(
                        found
                            .iter()
                            .map(|(name, _)| name.as_str())
                            .collect::<Vec<_>>(),
                        expected,
                        "{rows:?}"
                    );
                    assert!(found.iter().all(|(_, path)| path == "std/bolt.arcl"));
                    tested += 1;
                }
            }
        }
    }
    assert_eq!(tested, 432);
}

#[test]
fn selective_and_aliased_imports_work_and_prevent_collisions() {
    let (library, reports) = Library::open("main.arcl", &|name| {
        let text = match name {
            "a.arcl" => "arc 0.1.0\npart shared { in x = 1 }\npart only_a { in y = 2 }\n",
            "b.arcl" => "arc 0.1.0\npart shared { in x = 9 }\npart only_b { in z = 3 }\n",
            "main.arcl" => {
                "arc 0.1.0\nuse ./a { only_a }\nuse ./b { shared }\nuse ./a as first\nuse ./b as second\npart main {\n  p1 = first.shared { x = 4 }\n  p2 = second.shared { x = 5 }\n}\n"
            }
            _ => return None,
        };
        Some(Parsed::new(name, text))
    });
    assert!(reports.is_empty(), "{reports:?}");
    let root = library.root();
    assert!(library.find(root, "only_a").is_some());
    assert!(library.find(root, "only_b").is_none());
    assert_eq!(
        library
            .find(root, "shared")
            .and_then(|(f, _)| library.files.get(f))
            .map(|f| f.source.name.as_str()),
        Some("b.arcl")
    );
    assert_eq!(
        library
            .find(root, "first.shared")
            .and_then(|(f, _)| library.files.get(f))
            .map(|f| f.source.name.as_str()),
        Some("a.arcl")
    );
    assert_eq!(
        library
            .find(root, "second.shared")
            .and_then(|(f, _)| library.files.get(f))
            .map(|f| f.source.name.as_str()),
        Some("b.arcl")
    );
    let (design, eval_reports) = crate::design(&library, None).unwrap();
    assert!(eval_reports.is_empty(), "{eval_reports:?}");
    assert_eq!(design.root.name, "main");
}

#[test]
fn duplicate_import_symbol_names_both_sources_and_keeps_first() {
    let (library, reports) = Library::open("main.arcl", &|name| {
        let text = match name {
            "left.arcl" => "arc 0.1.0\npart gear { in z = 10 }\n",
            "right.arcl" => "arc 0.1.0\npart gear { in z = 20 }\n",
            "main.arcl" => "arc 0.1.0\nuse ./left\nuse ./right\npart main {}\n",
            _ => return None,
        };
        Some(Parsed::new(name, text))
    });
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert!(reports[0].message.contains("left.arcl"), "{reports:?}");
    assert!(reports[0].message.contains("right.arcl"), "{reports:?}");
    assert!(reports[0].fix.contains("as"), "{reports:?}");
    let winner = library
        .find(library.root(), "gear")
        .and_then(|(f, _)| library.files.get(f))
        .map(|f| f.source.name.as_str());
    assert_eq!(winner, Some("left.arcl"));
}

#[test]
fn export_part_and_underscore_prefix_control_visibility() {
    let (library, reports) = Library::open("main.arcl", &|name| {
        let text = match name {
            "mod_explicit.arcl" => {
                "arc 0.2.0\nexport part pub_a {}\npart internal {}\npart _hidden {}\n"
            }
            "mod_legacy.arcl" => "arc 0.1.0\npart open_a {}\npart _priv {}\n",
            "main.arcl" => "arc 0.2.0\nuse ./mod_explicit\nuse ./mod_legacy\npart main {}\n",
            _ => return None,
        };
        Some(Parsed::new(name, text))
    });
    assert!(reports.is_empty(), "{reports:?}");
    let root = library.root();
    assert!(library.find(root, "pub_a").is_some());
    assert!(library.find(root, "internal").is_none());
    assert!(library.find(root, "_hidden").is_none());
    assert!(library.find(root, "open_a").is_some());
    assert!(library.find(root, "_priv").is_none());

    let (_, priv_reports) = Library::open("bad.arcl", &|name| {
        let text = match name {
            "lib.arcl" => "arc 0.2.0\nexport part ok {}\npart _secret {}\npart unexported {}\n",
            "bad.arcl" => "arc 0.2.0\nuse ./lib { _secret, unexported, missing }\npart bad {}\n",
            _ => return None,
        };
        Some(Parsed::new(name, text))
    });
    assert_eq!(priv_reports.len(), 3, "{priv_reports:?}");
    assert!(priv_reports[0].message.contains("private"));
    assert!(priv_reports[1].message.contains("private"));
    assert!(priv_reports[2].message.contains("no part `missing`"));
}

#[test]
fn circular_use_reports_exact_cycle_trace() {
    let (_, reports) = Library::open("a.arcl", &|name| {
        let text = match name {
            "a.arcl" => "arc 0.1.0\nuse ./b\npart a {}\n",
            "b.arcl" => "arc 0.1.0\nuse ./a\npart b {}\n",
            _ => return None,
        };
        Some(Parsed::new(name, text))
    });
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].file, "b.arcl");
    assert_eq!(
        reports[0].message,
        "`a.arcl` uses this file too: a.arcl -> b.arcl -> a.arcl"
    );
}

#[test]
fn a_file_named_with_backslashes_gives_its_own_part_and_finds_its_neighbours() {
    let text = "arc 0.1.0\nuse ./calc/plan\npart pump {}\n\npart bolt {}\n";
    let (library, _) = Library::open("C:\\work\\pump.arcl", &|name| {
        let text = match name.replace('\\', "/").as_str() {
            "C:/work/pump.arcl" => text,
            "C:/work/calc/plan.arcl" => "arc 0.1.0\npart plan {}\n",
            _ => return None,
        };
        Some(Parsed::new(name, text))
    });
    let pump = library
        .files
        .iter()
        .find(|loaded| loaded.source.name.ends_with("pump.arcl"))
        .unwrap();
    assert_eq!(pump.main(), Some(0));
    assert_eq!(library.files.len(), 2);
    assert_eq!(
        super::lookup::beside("C:\\work\\pump.arcl", "../lib/seal"),
        "C:/lib/seal.arcl"
    );
}
