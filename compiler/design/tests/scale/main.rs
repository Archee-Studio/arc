#![cfg(test)]
mod semantics;
use arc_design::{Library, design};
use arc_syntax::{Source, nearest, parse};
use std::fmt::Write as _;

#[test]
#[ignore = "release benchmark"]
fn shaft() {
    let mut text = String::from("arc 0.1.0\npart shaft {\n");
    for i in 0..3000 {
        writeln!(
            text,
            "in d{i} = 20 mm assumed \"stock\"\nlet r{i} = d{i} / 2"
        )
        .unwrap();
    }
    text.push_str("bar = cylinder { d = d0, length = 40 mm }\n}\n");
    let lib = Library::load("shaft.arcl", &|_| Some(text.clone())).unwrap();
    let (model, bodies) = design(&lib, None).unwrap();
    assert_eq!(bodies.len(), 1);
    let assumptions = model.assumptions(&[]);
    assert_eq!(assumptions.len(), 3000);
    assert!(assumptions.iter().all(|a| a.values >= 1));
}

#[test]
#[ignore = "release benchmark"]
fn comments() {
    let mut text = String::from("arc 0.1.0\n");
    text.push_str(&"// dimension from drawing\n".repeat(250000));
    text.push_str("part shaft {\nbar = cylinder { d = 20 mm, length = 40 mm }\n}\n");
    let (file, reports) = parse(&Source::new("shaft.arcl", text));
    assert!(reports.is_empty());
    assert_eq!(file.parts.len(), 1);
}

#[test]
#[ignore = "release benchmark"]
fn spelling() {
    let names: Vec<_> = (0..20000)
        .map(|i| format!("shaft_bearing_clearance_diameter_{i}"))
        .collect();
    for i in 0..10 {
        let word = format!("shaft_bearing_clearance_diametre_{i}");
        assert_eq!(
            nearest(&word, names.iter().map(String::as_str)),
            Some(names[i].as_str())
        );
    }
}

#[test]
#[ignore = "release benchmark"]
fn imports() {
    let mut text = String::from("arc 0.1.0\n");
    for i in 0..12000 {
        writeln!(text, "use unit{i}").unwrap();
    }
    text.push_str("part shaft {\n}\n");
    let library = Library::load("shaft.arcl", &|path| {
        if path == "shaft.arcl" {
            Some(text.clone())
        } else {
            Some(format!(
                "arc 0.1.0\npart {} {{\n}}\n",
                path.trim_end_matches(".arcl")
            ))
        }
    })
    .unwrap();
    assert_eq!(library.files.len(), 12001);
}

#[test]
#[ignore = "release benchmark"]
fn annotated() {
    let mut text = String::from("arc 0.1.0\n");
    text.push_str(&"// dimension from drawing\n".repeat(250000));
    text.push_str("part shaft {\nin d = 20 mm\nbar = cylinder { d = d, length = 40 mm }\n}\n");
    let lib = Library::load("shaft.arcl", &|_| Some(text.clone())).unwrap();
    let (model, bodies) = design(&lib, None).unwrap();
    assert_eq!(bodies.len(), 1);
    assert_eq!(model.root.facts[0].line, 250003);
}

#[test]
#[ignore = "release benchmark"]
fn gearbox() {
    let text = include_str!("../../../../tools/arc/tests/parts/gearbox.arcl");
    for _ in 0..25 {
        let lib = Library::load("gearbox.arcl", &|path| {
            (path == "gearbox.arcl").then(|| text.to_owned())
        })
        .unwrap();
        let (model, bodies) = design(&lib, None).unwrap();
        assert!(!bodies.is_empty());
        assert!(!model.assumptions(&[]).is_empty());
    }
}

enum Chain {
    Active,
    Omitted,
}

fn assembly(count: usize, chain: Chain) {
    let omitted = matches!(chain, Chain::Omitted);
    let mut text = String::from("arc 0.1.0\npart stack {\n");
    for i in 0..=count {
        writeln!(text, "p{i} = cylinder {{ d = 10 mm, length = 2 mm }}").unwrap();
    }
    for i in (1..=count).rev() {
        let fields = if omitted && i == 1 {
            " { count = 0 }"
        } else {
            ""
        };
        writeln!(text, "join p{i} on p{}.end{fields}", i - 1).unwrap();
    }
    text.push_str("}\n");
    let lib = Library::load("stack.arcl", &|_| Some(text.clone())).unwrap();
    let (model, bodies) = design(&lib, None).unwrap();
    let expected = if omitted { 1 } else { count + 1 };
    assert_eq!(model.root.nodes.len(), expected);
    assert_eq!(bodies[0].leaves.len(), expected);
}

#[test]
fn reversed_joins_resolve_from_the_base() {
    assembly(16, Chain::Active);
    assembly(16, Chain::Omitted);
}

#[test]
#[ignore = "release benchmark"]
fn omitted() {
    assembly(800, Chain::Omitted);
}

#[test]
#[ignore = "release benchmark"]
fn stack() {
    assembly(4000, Chain::Active);
}
