use arc_design::{Design, Library, design};

use super::super::tongue::Tongue;
use super::{Line, Trace, View, cut};

fn built() -> Design {
    let text = "arc 0.1.0\n\npart rig {\n  a = 1\n}\n";
    let library = Library::load("rig.arcl", &|_| Some(text.to_owned())).unwrap();
    design(&library, None).unwrap().0
}

#[test]
fn the_sizes_of_a_cut_are_measured_on_it() {
    let outer = [
        [0.0, 0.0],
        [300.0, 0.0],
        [300.0, 45.0],
        [250.0, 45.0],
        [250.0, 168.0],
        [290.0, 168.0],
        [290.0, 200.0],
        [236.0, 200.0],
        [236.0, 30.0],
        [64.0, 30.0],
        [64.0, 200.0],
        [10.0, 200.0],
        [10.0, 168.0],
        [50.0, 168.0],
        [50.0, 45.0],
        [0.0, 45.0],
    ];
    let plain = View {
        path: String::new(),
        lines: vec![Trace {
            line: Line::Bold,
            points: [outer.as_slice(), &outer[..1]].concat(),
        }],
        faces: vec![outer.to_vec()],
        web: None,
    };
    let webbed = View {
        web: Some(14.0),
        ..plain.clone()
    };
    let board = cut(&[&plain, &webbed], Tongue::of(&built().root)).unwrap();
    assert!(board.crowded().is_empty(), "{:?}", board.crowded());
    let svg = board.drawing().svg();
    for text in ["14", "32", "45", "200", "300", "t = 14"] {
        assert!(svg.contains(&format!(">{text}<")), "{text}");
    }
}
