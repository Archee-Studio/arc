use super::{Source, parse};
use crate::Lines as _;
use std::{hint::black_box, time::Instant};

#[test]
#[ignore = "manual parser timings in microseconds"]
fn parser_costs() {
    for n in [100, 1000, 4000] {
        for case in ["distinct", "duplicate", "invalid"] {
            let mut text = String::from("arc 0.1.0\npart sample {\n");
            for i in 0..n {
                match case {
                    "distinct" => text.line(format_args!("  length{i} = 1 mm")),
                    "duplicate" => text.push_str("  length = 1 mm\n"),
                    _ => text.push_str("  🧰\n"),
                }
            }
            text.push_str("}\n");
            let source = Source::new("sample.arcl", text);
            let mut times = Vec::new();
            for _ in 0..11 {
                let start = Instant::now();
                let (file, reports) = parse(black_box(&source));
                times.push(start.elapsed().as_micros());
                if case == "distinct" {
                    assert_eq!(file.parts[0].members.len(), n);
                }
                assert_eq!(
                    reports.len(),
                    match case {
                        "distinct" => 0,
                        "duplicate" => n - 1,
                        _ => n,
                    }
                );
            }
            times.sort_unstable();
            println!("parse {case} {n} {}", times[5]);
        }
    }
}

#[test]
fn duplicate_inputs_and_assignments_report_in_source_order() {
    for n in [0, 8, 9, 96, 128, 1024] {
        let mut text =
            String::from("arc 0.1.0\npart plate {\n  in width = 12 mm\n  height = 1 mm\n");
        for i in 0..n {
            text.line(format_args!("  extra{i} = 2 mm"));
        }
        text.push_str("  width = 3 mm\n  let height = 5 mm\n}\n");
        let source = Source::new("plate.arcl", text);
        let (_, reports) = parse(&source);
        let found: Vec<_> = reports
            .iter()
            .map(|r| (r.line, r.column, r.message.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (n + 5, 3, "`width` is given twice in this part"),
                (n + 6, 7, "`height` is given twice in this part")
            ]
        );
    }
}
