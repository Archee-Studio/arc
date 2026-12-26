use super::Cause;
use super::Record;

#[test]
fn idle_intersection_matches_full_rule_identity_and_first_root_order() {
    let item = arc_rules::Idle {
        rule: "clearance".into(),
        kinds: vec!["shaft".into()],
        file: "fit.arql".into(),
        line: 2,
    };
    let other = arc_rules::Idle {
        line: 3,
        ..item.clone()
    };
    let file = arc_rules::Idle {
        file: "other.arql".into(),
        ..item.clone()
    };
    let kind = arc_rules::Idle {
        kinds: vec!["plate".into()],
        ..item.clone()
    };
    let rows = [
        vec![other.clone(), file, item.clone(), kind, item.clone()],
        vec![item.clone(), other],
        vec![],
        vec![item],
    ];
    let mut kept = None;
    for (i, row) in rows.iter().enumerate() {
        super::intersect(&mut kept, row.clone());
        let expected: Vec<_> = rows[0]
            .iter()
            .filter(|r| rows[..=i].iter().all(|set| set.contains(r)))
            .cloned()
            .collect();
        assert_eq!(kept.as_ref(), Some(&expected));
    }
}

#[test]
fn permuted_large_rule_sets_keep_first_root_order() {
    let first: Vec<_> = (0..64)
        .map(|line| arc_rules::Idle {
            rule: "fit".into(),
            kinds: vec![],
            file: "fit.arql".into(),
            line,
        })
        .collect();
    let mut kept = Some(first.clone());
    let shared: Vec<_> = first.into_iter().step_by(2).collect();
    let reversed = shared.iter().rev().cloned().collect();
    super::intersect(&mut kept, reversed);
    assert_eq!(kept, Some(shared));
}

fn record(files: &[(&str, &str)]) -> Record {
    Record::new(
        files
            .iter()
            .map(|(name, text)| ((*name).to_owned(), format!("arc 0.1.0\n\n{text}")))
            .collect(),
    )
}

#[test]
fn only_files_nothing_uses_become_designs() {
    let found = record(&[
        (
            "stand.arcl",
            "use ./post\n\npart stand {\n  leg = post {}\n}\n",
        ),
        (
            "post.arcl",
            "part post {\n  bar = cylinder { d = 20 mm, length = 90 mm }\n}\n",
        ),
    ])
    .check();
    assert!(found.pass(), "{:?}", found.problems);
    assert_eq!(found.designs.keys().collect::<Vec<_>>(), ["stand.arcl"]);
}

#[test]
fn a_broken_shared_file_is_reported_once() {
    let found = record(&[
        (
            "stand.arcl",
            "use ./post\n\npart stand {\n  leg = post {}\n}\n",
        ),
        ("post.arcl", "part post {\n  bar = \n}\n"),
    ])
    .check();
    assert_eq!(found.problems.len(), 1, "{:?}", found.problems);
    assert!(
        found
            .problems
            .iter()
            .all(|problem| problem.cause == Cause::Text)
    );
}
