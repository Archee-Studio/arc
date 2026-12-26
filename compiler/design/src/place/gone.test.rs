use super::closure;
use crate::Parsed;
use std::collections::HashSet;
use std::fmt::Write as _;

#[test]
fn omitted_chains_match_fixed_point_on_every_three_part_graph() {
    let names = ["a", "b", "c"];
    for graph in 0..512 {
        let mut text = String::from("arc 0.1.0\npart stack {\n");
        let mut edges = Vec::new();
        for (i, &from) in names.iter().enumerate() {
            for (j, &to) in names.iter().enumerate() {
                if graph & (1 << (i * 3 + j)) != 0 {
                    writeln!(text, "join {to} on {from}.end").unwrap();
                    edges.push((from, to));
                }
            }
        }
        text.push_str("}\n");
        let parsed = Parsed::new("stack.arcl", text);
        assert!(parsed.reports.is_empty(), "{:?}", parsed.reports);
        for mask in 0..8 {
            let seeds: Vec<_> = names
                .iter()
                .enumerate()
                .filter_map(|(i, &name)| (mask & (1 << i) != 0).then_some(name))
                .collect();
            let mut expected: HashSet<_> = seeds.iter().copied().map(str::to_owned).collect();
            for _ in names {
                for &(from, to) in &edges {
                    if expected.contains(from) {
                        expected.insert(to.to_owned());
                    }
                }
            }
            let refs: Vec<_> = parsed.file.parts[0].members.iter().collect();
            assert_eq!(closure(&refs, seeds), expected);
        }
    }
}

#[test]
fn secondary_hosts_and_chain_members_trigger_only_hosted_chains() {
    let parsed = Parsed::new(
        "stack.arcl",
        "arc 0.1.0\npart stack {\njoin a, b on c.top, d.left\njoin b, e\njoin f on a\n}\n",
    );
    assert!(parsed.reports.is_empty(), "{:?}", parsed.reports);
    let refs: Vec<_> = parsed.file.parts[0].members.iter().collect();
    assert_eq!(
        closure(&refs, vec!["d"]),
        HashSet::from(["a", "b", "d", "f"].map(str::to_owned))
    );
    assert_eq!(
        closure(&refs, vec!["b"]),
        HashSet::from(["a", "b", "f"].map(str::to_owned))
    );
}
