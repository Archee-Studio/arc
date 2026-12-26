use super::{Assumption, Engine};
use crate::{Ask, Design, Library, Quantity, Value, design};
use arc_syntax::Basis;

fn shaft() -> (Library, Design) {
    let text = "arc 0.1.0\npart shaft {\nin a = 10 mm assumed \"A\"\nin b = 15 mm assumed \"B\"\nin c = 25 mm assumed \"C\"\nbar = cylinder { d = a, length = b + c }\n}\n";
    let library = Library::load("shaft.arcl", &|_| Some(text.to_owned())).unwrap();
    let (model, _) = design(&library, None).unwrap();
    assert_eq!(model.origins.len(), 3);
    (library, model)
}

#[test]
fn every_three_vertex_dependency_graph_matches_transitive_closure() {
    let (library, mut model) = shaft();
    let names = ["shaft.a", "shaft.b", "shaft.c"];
    let ask = Ask::default();
    let engine = Engine::new(&library, &ask);
    let mut comparisons = 0;
    for edges in 0..512 {
        engine.reads.users.borrow_mut().clear();
        let mut reach = [[false; 3]; 3];
        for (i, from) in names.iter().enumerate() {
            for (j, to) in names.iter().enumerate() {
                if edges & (1 << (3 * i + j)) != 0 {
                    reach[i][j] = true;
                    engine.reads.record((*from).into(), to);
                }
            }
        }
        for k in 0..3 {
            for i in 0..3 {
                for j in 0..3 {
                    reach[i][j] |= reach[i][k] && reach[k][j];
                }
            }
        }
        engine.ground(&mut model);
        for (j, name) in names.iter().enumerate() {
            let fact = model
                .root
                .facts
                .iter()
                .find(|fact| format!("shaft.{}", fact.name) == *name)
                .unwrap();
            let expected: Vec<_> = names
                .iter()
                .enumerate()
                .filter_map(|(i, path)| reach[i][j].then_some(*path))
                .collect();
            assert_eq!(fact.rests, expected, "edges={edges} target={name}");
            comparisons += 1;
        }
    }
    assert_eq!(comparisons, 1536);
}

fn reference(model: &Design, tests: &[&[String]]) -> Vec<Assumption> {
    let mut groups: Vec<Assumption> = Vec::new();
    for g in model
        .origins
        .iter()
        .filter(|g| g.origin.basis == Basis::Assumed)
    {
        let same = groups.iter_mut().find(|a| {
            a.file == g.file
                && a.line == g.line
                && a.reason == g.origin.reason
                && a.value == g.value
                && a.paths
                    .iter()
                    .any(|p| p.rsplit('.').next() == g.path.rsplit('.').next())
        });
        if let Some(a) = same {
            a.paths.push(g.path.clone());
        } else {
            groups.push(Assumption {
                paths: vec![g.path.clone()],
                value: g.value.clone(),
                reason: g.origin.reason.clone(),
                file: g.file.clone(),
                line: g.line,
                checks: 0,
                values: 0,
            });
        }
    }
    for group in &mut groups {
        let touches = |row: &[String]| row.iter().any(|p| group.paths.contains(p));
        group.checks = model
            .checks
            .iter()
            .map(|c| c.rests.as_slice())
            .chain(tests.iter().copied())
            .filter(|row| touches(row))
            .count();
        group.values = model
            .root
            .walk()
            .flat_map(|n| &n.facts)
            .filter(|f| !matches!(f.value, Value::Thing { .. }) && touches(&f.rests))
            .count();
    }
    groups.sort_by_key(|g| std::cmp::Reverse((g.checks + g.values, g.checks)));
    groups
}

#[test]
fn grouped_impacts_match_scan_even_with_colliding_buckets() {
    let (_, mut model) = shaft();
    let baseline = model.origins[0].clone();
    let mut zero = Quantity::plain(-0.0);
    zero.worked = false;
    let values = [
        Value::Number(zero),
        Value::Number(Quantity::plain(0.0)),
        Value::Number(Quantity::plain(1.0)),
        Value::Text("stock".into()),
    ];
    let paths = ["shaft.a", "other.a", "shaft.b"];
    let mut cases = 0;
    for mut code in 0..12_usize.pow(3) {
        model.origins.clear();
        for _ in 0..3 {
            let mut ground = baseline.clone();
            ground.path = paths[code % 3].into();
            ground.value = values[code / 3 % 4].clone();
            model.origins.push(ground);
            code /= 12;
        }
        let refs = ["shaft.a", "other.a", "shaft.a", "shaft.b"].map(str::to_owned);
        let rows = [&refs[..], &refs[1..2], &refs[0..0], &refs[3..]];
        let expected = reference(&model, &rows);
        assert_eq!(model.assumptions(&rows), expected);
        assert_eq!(model.grouped(&rows, |_| 0), expected);
        cases += 1;
    }
    assert_eq!(cases, 1728);
}
