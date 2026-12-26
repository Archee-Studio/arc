use std::collections::{BTreeMap, BTreeSet};

use super::{DepGraph, WaveError};
use crate::design;
use crate::library::Library;

fn load_map(entry: &str, files: &[(&str, &str)]) -> Library {
    let map: BTreeMap<&str, &str> = files.iter().copied().collect();
    Library::load(entry, &|path| map.get(path).map(|s| (*s).to_owned()))
        .expect("library should load")
}

#[test]
fn housing_change_does_not_invalidate_drivetrain() {
    let files = [
        (
            "spec.arcl",
            "arc 0.1.0\nexport part spec_dims {\n  seal bore_d = 40 mm\n  seal width = 12 mm\n}\n",
        ),
        (
            "housing.arcl",
            "arc 0.1.0\nuse ./spec\nexport part housing {\n  in d = 40 mm\n  body = cylinder { d = d, length = 30 mm }\n}\n",
        ),
        (
            "drivetrain.arcl",
            "arc 0.1.0\nuse ./spec\nexport part drivetrain {\n  in d = 20 mm\n  shaft = cylinder { d = d, length = 80 mm }\n}\n",
        ),
        (
            "assembly.arcl",
            "arc 0.1.0\nuse ./housing\nuse ./drivetrain\npart assembly {\n  h = housing { d = 40 mm }\n  d = drivetrain { d = 20 mm }\n}\n",
        ),
    ];
    let library = load_map("assembly.arcl", &files);
    let graph = DepGraph::from_library(&library);

    let housing_affected = graph.affected_files("housing.arcl");
    assert_eq!(
        housing_affected,
        BTreeSet::from(["housing.arcl".to_owned(), "assembly.arcl".to_owned()])
    );
    assert!(!housing_affected.contains("drivetrain.arcl"));
    assert!(!housing_affected.contains("spec.arcl"));

    let drivetrain_affected = graph.affected_files("drivetrain.arcl");
    assert_eq!(
        drivetrain_affected,
        BTreeSet::from(["drivetrain.arcl".to_owned(), "assembly.arcl".to_owned()])
    );
    assert!(!drivetrain_affected.contains("housing.arcl"));

    let spec_affected = graph.affected_files("spec.arcl");
    assert_eq!(
        spec_affected,
        BTreeSet::from([
            "spec.arcl".to_owned(),
            "housing.arcl".to_owned(),
            "drivetrain.arcl".to_owned(),
            "assembly.arcl".to_owned(),
        ])
    );

    let part_affected = graph.affected_parts("housing");
    assert_eq!(
        part_affected,
        BTreeSet::from([
            "housing.arcl::housing".to_owned(),
            "assembly.arcl::assembly".to_owned(),
        ])
    );
    assert!(!part_affected.contains("drivetrain.arcl::drivetrain"));
}

#[test]
fn tracks_fact_level_dependencies_within_and_across_parts() {
    let files = [
        (
            "base.arcl",
            "arc 0.1.0\nexport part hub {\n  in outer = 60 mm\n  wall = outer / 4\n}\n",
        ),
        (
            "top.arcl",
            "arc 0.1.0\nuse ./base\npart top {\n  h = hub { outer = 60 mm }\n  clearance = h.wall + 2 mm\n  total = clearance * 2\n}\n",
        ),
    ];
    let library = load_map("top.arcl", &files);
    let graph = DepGraph::from_library(&library);

    let affected = graph.affected_facts("base.arcl::hub.wall");
    assert!(affected.contains("base.arcl::hub.wall"));
    assert!(affected.contains("top.arcl::top.clearance"));
    assert!(affected.contains("top.arcl::top.total"));
    assert!(!affected.contains("base.arcl::hub.outer"));
}

#[test]
fn eval_waves_groups_independent_subassemblies_and_merges_deterministically() {
    let files = [
        (
            "leaf_a.arcl",
            "arc 0.1.0\nexport part leaf_a {\n  in x = 10 mm\n}\n",
        ),
        (
            "leaf_b.arcl",
            "arc 0.1.0\nexport part leaf_b {\n  in y = 20 mm\n}\n",
        ),
        (
            "mid_a.arcl",
            "arc 0.1.0\nuse ./leaf_a\nexport part mid_a {\n  a = leaf_a { x = 10 mm }\n}\n",
        ),
        (
            "mid_b.arcl",
            "arc 0.1.0\nuse ./leaf_b\nexport part mid_b {\n  b = leaf_b { y = 20 mm }\n}\n",
        ),
        (
            "root.arcl",
            "arc 0.1.0\nuse ./mid_a\nuse ./mid_b\npart root {\n  ma = mid_a { }\n  mb = mid_b { }\n}\n",
        ),
    ];
    let library = load_map("root.arcl", &files);
    let graph = DepGraph::from_library(&library);

    let waves = graph.eval_waves().expect("acyclic waves");
    assert_eq!(
        waves,
        vec![
            vec![
                "leaf_a.arcl::leaf_a".to_owned(),
                "leaf_b.arcl::leaf_b".to_owned(),
            ],
            vec![
                "mid_a.arcl::mid_a".to_owned(),
                "mid_b.arcl::mid_b".to_owned(),
            ],
            vec!["root.arcl::root".to_owned()],
        ]
    );

    let file_waves = graph.eval_file_waves().expect("acyclic file waves");
    assert_eq!(
        file_waves,
        vec![
            vec!["leaf_a.arcl".to_owned(), "leaf_b.arcl".to_owned()],
            vec!["mid_a.arcl".to_owned(), "mid_b.arcl".to_owned()],
            vec!["root.arcl".to_owned()],
        ]
    );

    let run = || {
        graph
            .eval_parallel_waves(|part, done| -> Result<String, String> {
                let mut deps: Vec<String> = graph
                    .part_deps(part)
                    .into_iter()
                    .map(|d| done.get(&d).cloned().unwrap_or_default())
                    .collect();
                deps.sort();
                Ok(format!("{part}[{}]", deps.join(",")))
            })
            .expect("parallel eval")
    };
    let first = run();
    let second = run();
    assert_eq!(
        serde_json::to_string(&first).expect("json 1"),
        serde_json::to_string(&second).expect("json 2")
    );
    assert_eq!(first.len(), 5);
}

#[test]
fn eval_parallel_waves_propagates_errors_cleanly() {
    let files = [(
        "a.arcl",
        "arc 0.1.0\nexport part p1 { x = 1 mm }\nexport part p2 { y = 2 mm }\n",
    )];
    let library = load_map("a.arcl", &files);
    let graph = DepGraph::from_library(&library);
    let err = graph
        .eval_parallel_waves(|part, _| -> Result<usize, String> {
            if part.ends_with("p1") {
                Err("boom".to_owned())
            } else {
                Ok(1)
            }
        })
        .expect_err("should fail");
    assert_eq!(err, WaveError::Eval("boom".to_owned()));
}

#[test]
fn byte_for_byte_determinism_proof_on_multipart_designs() {
    let files = [
        (
            "housing.arcl",
            "arc 0.1.0\nexport part housing {\n  in outer = 80 mm\n  in bore = 42 mm\n  in length = 40 mm\n  body = tube { d = outer, bore = bore, length = length }\n  check outer > bore\n}\n",
        ),
        (
            "shaft.arcl",
            "arc 0.1.0\nexport part shaft {\n  in d = 40 mm\n  in length = 90 mm\n  bar = cylinder { d = d, length = length }\n  check d > 0 mm\n}\n",
        ),
        (
            "assembly.arcl",
            "arc 0.1.0\nuse ./housing\nuse ./shaft\npart assembly {\n  h = housing { outer = 80 mm, bore = 42 mm, length = 40 mm }\n  s = shaft { d = 40 mm, length = 90 mm }\n  join s on h.body.top { centred = true }\n  check h.bore > s.d\n}\n",
        ),
    ];
    let lib_a = load_map("assembly.arcl", &files);
    let lib_b = load_map("assembly.arcl", &files);
    let (design_a, bodies_a) = design(&lib_a, None).expect("solve a");
    let (design_b, bodies_b) = design(&lib_b, None).expect("solve b");

    let json_a = serde_json::to_vec(&design_a).expect("serialize a");
    let json_b = serde_json::to_vec(&design_b).expect("serialize b");
    assert_eq!(json_a, json_b);
    assert_eq!(bodies_a.len(), bodies_b.len());

    let graph_a = DepGraph::from_library(&lib_a);
    let graph_b = DepGraph::from_library(&lib_b);
    assert_eq!(graph_a, graph_b);
    assert_eq!(graph_a.eval_waves(), graph_b.eval_waves());
}

#[test]
fn dense_topo_waves_and_closure_match_lex_order_and_detect_cycles() {
    let files = [(
        "dag.arcl",
        "arc 0.1.0\nexport part d { in x = 1 mm }\nexport part b { x = d }\nexport part c { x = d }\nexport part a {\n  x = b\n  y = c\n}\n",
    )];
    let lib = load_map("dag.arcl", &files);
    let graph = DepGraph::from_library(&lib);
    assert_eq!(
        graph.eval_waves().expect("acyclic"),
        vec![
            vec!["dag.arcl::d".to_owned()],
            vec!["dag.arcl::b".to_owned(), "dag.arcl::c".to_owned()],
            vec!["dag.arcl::a".to_owned()],
        ]
    );
    assert_eq!(
        graph.affected_parts("d"),
        BTreeSet::from([
            "dag.arcl::a".to_owned(),
            "dag.arcl::b".to_owned(),
            "dag.arcl::c".to_owned(),
            "dag.arcl::d".to_owned(),
        ])
    );
    let cyc = [(
        "cyc.arcl",
        "arc 0.1.0\nexport part p { x = q }\nexport part q { x = p }\n",
    )];
    let clib = load_map("cyc.arcl", &cyc);
    let cgraph = DepGraph::from_library(&clib);
    let err = cgraph.eval_waves().expect_err("must detect cycle");
    assert_eq!(
        err,
        vec!["cyc.arcl::p".to_owned(), "cyc.arcl::q".to_owned()]
    );
}
