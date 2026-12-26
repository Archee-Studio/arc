use arc::{Record, Source, format};
use arc_rules::judge;

fn formatted(name: &str, text: &str) -> String {
    let once = format(&Source::new(name, text));
    assert_eq!(once, format(&Source::new(name, &once)));
    once
}

#[test]
fn compiled_tube_and_rule_agree_with_integer_wall_oracle() {
    let mut outcomes = [0; 2];
    for bore in 1..=12 {
        for wall in 1..=8 {
            let source = format!(
                "arc 0.1.0\npart pipe {{\nin bore = {bore} mm\nin outer = bore + 2 * {wall} mm\nbody = tube {{ d = outer, bore = bore, length = 50 mm }}\ncheck outer > bore\n}}\n"
            );
            for text in [&source, &formatted("pipe.arcl", &source)] {
                let record = Record {
                    files: [("pipe.arcl".to_owned(), text.clone())].into(),
                    ..Record::default()
                };
                let model = record.design("pipe.arcl", None).expect("pipe compiles");
                let diameter = model
                    .root
                    .fact("outer")
                    .and_then(arc::Value::number)
                    .expect("diameter");
                assert_eq!(diameter.dims, [6, 0, 0, 0, 0]);
                assert!((diameter.base - f64::from(bore + 2 * wall)).abs() < 1e-10);
                assert_eq!(model.checks.len(), 1);
                assert!(model.checks[0].pass);
                for limit in 1..=9 {
                    let rule = format!(
                        "arc 0.1.0\nrule wall_limit {{\nfor t in tube\ncheck (t.d - t.bore) / 2 >= {limit} mm\n}}\n"
                    );
                    for query in [&rule, &formatted("wall.arql", &rule)] {
                        let result =
                            judge(&model, &Source::new("wall.arql", query)).expect("rule compiles");
                        assert!(result.idle.is_empty());
                        assert_eq!(result.verdicts.len(), 1);
                        let pass = result.verdicts[0].pass;
                        assert_eq!(pass, wall >= limit);
                        outcomes[usize::from(pass)] += 1;
                    }
                }
            }
        }
    }
    assert_eq!(outcomes, [1728, 1728]);
}

#[test]
fn invalid_dimensions_never_produce_a_design() {
    for unit in ["s", "N", "kg", "MPa"] {
        let text = format!(
            "arc 0.1.0\npart pipe {{\nin d = 30 mm + 2 {unit}\nbody = cylinder {{ d = d, length = 50 mm }}\n}}\n"
        );
        let record = Record {
            files: [("pipe.arcl".to_owned(), text)].into(),
            ..Record::default()
        };
        assert!(record.design("pipe.arcl", None).is_err());
    }
}

#[test]
fn every_binary_pair_has_the_declared_binding_order() {
    use arc_syntax::{ExprKind, Op, expression};
    let levels: &[&[Op]] = &[
        &[Op::Or],
        &[Op::And],
        &[
            Op::Equal,
            Op::Differ,
            Op::Less,
            Op::AtMost,
            Op::More,
            Op::AtLeast,
        ],
        &[Op::Add, Op::Sub],
        &[Op::Mul, Op::Div],
        &[Op::Power],
    ];
    let mut pairs = 0;
    for (i, left) in levels.iter().enumerate() {
        for &first in *left {
            for (j, right) in levels.iter().enumerate() {
                for &second in *right {
                    let text = format!("a {} b {} c", first.text(), second.text());
                    let (expr, errors) = expression(&Source::new("order.arcl", &text));
                    assert!(errors.is_empty(), "{text} {errors:?}");
                    let ExprKind::Binary(root, l, r) = expr.expect("expression").kind else {
                        panic!("expected binary")
                    };
                    if i == 2 && j == 2 {
                        assert_eq!(root, Op::And, "{text}");
                        assert!(matches!(l.kind, ExprKind::Binary(op, ..) if op == first));
                        assert!(matches!(r.kind, ExprKind::Binary(op, ..) if op == second));
                    } else if i < j || (i == j && first == Op::Power) {
                        assert_eq!(root, first);
                        assert!(matches!(r.kind, ExprKind::Binary(op, ..) if op == second));
                    } else {
                        assert_eq!(root, second);
                        assert!(matches!(l.kind, ExprKind::Binary(op, ..) if op == first));
                    }
                    pairs += 1;
                }
            }
        }
    }
    assert_eq!(pairs, 169);
}
