use super::{Format, Pick, listed};
use serde::Serialize;

#[derive(Serialize)]
struct Sample<'a> {
    path: &'a str,
    name: &'a str,
    value: f64,
    unit: &'a str,
    text: &'a str,
}

#[test]
fn alike_matches_path_and_compact_formats_dense_lines() {
    let rows = [
        Sample {
            path: "design.slow_plan.bearing_d",
            name: "bearing_d",
            value: 80.0,
            unit: "mm",
            text: "80 mm",
        },
        Sample {
            path: "design.belt.ratio",
            name: "ratio",
            value: 2.5,
            unit: "",
            text: "2.5",
        },
    ];
    let like = vec!["slow_plan".to_owned()];
    let pick = Pick {
        fields: &[],
        names: &[],
        like: &like,
        format: Format::Compact,
    };
    let (out, ok) = listed(&rows, pick).expect("listed");
    assert!(ok);
    assert_eq!(out, "design.slow_plan.bearing_d=80 mm\n");
    let structured = [serde_json::json!({
        "path": "design.box.landed",
        "name": "landed",
        "value": {"place": "[0, 0, 0]"},
        "unit": "",
        "text": "at [0, 0, 0]"
    })];
    let all_pick = Pick {
        fields: &[],
        names: &[],
        like: &[],
        format: Format::Compact,
    };
    let (out2, ok2) = listed(&structured, all_pick).expect("listed structured");
    assert!(ok2);
    let out2_pick = vec!["belt|slow_plan".to_owned()];
    let pipe_pick = Pick {
        fields: &[],
        names: &[],
        like: &out2_pick,
        format: Format::Compact,
    };
    let (pipe_out, pipe_ok) = listed(&rows, pipe_pick).expect("pipe listed");
    assert!(pipe_ok);
    assert!(pipe_out.contains("bearing_d=80 mm"), "{pipe_out}");
    assert!(pipe_out.contains("ratio=2.5"), "{pipe_out}");
    assert_eq!(out2, "design.box.landed=at [0, 0, 0]\n");
}

#[test]
fn fields_and_compact_format_selected_keys_inline() {
    let rows = [Sample {
        path: "design.gear.teeth",
        name: "teeth",
        value: 24.0,
        unit: "",
        text: "24",
    }];
    let fields = vec!["path".to_owned(), "value".to_owned()];
    let pick = Pick {
        fields: &fields,
        names: &[],
        like: &[],
        format: Format::Compact,
    };
    let (out, ok) = listed(&rows, pick).expect("listed");
    assert!(ok);
    assert_eq!(out, "path=design.gear.teeth value=24.0\n");
}
