use super::super::{Fill, Look, Placed};
use super::*;

fn look(handle: &str) -> Look {
    Look {
        handle: handle.to_owned(),
        layer: 0,
        color: None,
        linetype: None,
        lineweight: None,
        stretch: None,
    }
}

#[test]
fn a_scene_reads_as_the_studio_parses_it() {
    let sheet = Sheet {
        units: "millimeters".to_owned(),
        layout: "A3".to_owned(),
        views: vec!["Model".to_owned(), "A3".to_owned()],
        extents: [0.0, 0.0, 420.0, 297.000_000_4],
        layers: vec![Layer {
            name: "0".to_owned(),
            color: Color::Index(7),
            linetype: "Continuous".to_owned(),
            lineweight: None,
            off: true,
            locked: false,
        }],
        items: vec![
            Item {
                id: 0,
                look: Look {
                    color: Some(Color::Rgb([255, 0, 16])),
                    lineweight: Some(50),
                    stretch: Some(2.0),
                    ..look("2F")
                },
                mark: Mark::Line([0.0, 0.5, 12.0, 1.234_567_89]),
            },
            Item {
                id: 1,
                look: look("30"),
                mark: Mark::Hatch(Fill {
                    loops: vec![vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0]],
                    solid: true,
                    pattern: Some("SOLID".to_owned()),
                    angle: 45.0,
                    scale: 2.0,
                    lines: Vec::new(),
                }),
            },
            Item {
                id: 2,
                look: look("31"),
                mark: Mark::Insert(Placed {
                    block: "B".to_owned(),
                    at: [1.0, 2.0],
                    scale: [1.0, -1.0],
                    rotation: 0.0,
                    attribs: Vec::new(),
                    array: None,
                }),
            },
        ],
        parts: vec![
            ("frame.border".to_owned(), vec![1]),
            ("shaft.1".to_owned(), vec![0]),
        ],
        groups: vec![
            PartGroup {
                key: "sheet".to_owned(),
                name: "Sheet and title block".to_owned(),
                annotates: true,
            },
            PartGroup {
                key: "shafts".to_owned(),
                name: "Shafts".to_owned(),
                annotates: false,
            },
        ],
        group_of: vec![Some(1), Some(0), None],
        linetypes: vec![("DASHED".to_owned(), vec![6.0, -1.5])],
        paper_dashes: true,
        bundles: vec![vec!["2F".to_owned(), "30".to_owned()]],
        labels: vec![Label {
            name: "shaft_1".to_owned(),
            about: "shaft".to_owned(),
        }],
        ..Sheet::default()
    };
    let json = serde_json::to_string(&sheet).unwrap();
    assert_eq!(
        json,
        concat!(
            r#"{"v":1,"u":"millimeters","ly":"A3","vs":["Model","A3"],"x":[0,0,420,297],"#,
            r#""l":[{"n":"0","c":7,"lt":"Continuous","f":true}],"b":[],"e":["#,
            r##"{"h":"2F","l":0,"c":"#ff0010","lz":2,"lw":50,"t":"L","p":[0,0.5,12,1.234568]},"##,
            r#"{"h":"30","l":0,"t":"H","ls":[[0,0,1,0,1,1]],"so":true,"pn":"SOLID"},"#,
            r#"{"h":"31","l":0,"t":"I","bk":"B","p":[1,2],"sy":-1}],"#,
            r#""pt":{"frame.border":[1],"shaft.1":[0]},"#,
            r#""pk":[{"k":"sheet","n":"Sheet and title block","a":true},{"k":"shafts","n":"Shafts"}],"#,
            r#""pg":[1,0,-1],"ln":{"DASHED":[6,-1.5]},"pl":true,"gr":[["2F","30"]],"gn":[["shaft_1","shaft"]]}"#
        )
    );
}
