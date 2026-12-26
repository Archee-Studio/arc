use super::*;

#[test]
fn studio_batches_read_as_typed_ops() {
    let body: SheetOpsBody = serde_json::from_str(
        r##"{"base_revision":"abc","ops":[
            {"id":"1","author":"user","kind":"move","handles":["2A"],"params":{"dx":1,"dy":-2}},
            {"id":"2","author":"agent","kind":"delete","handles":["2B"],"params":{}},
            {"id":"3","author":"user","kind":"set_props","handles":["2C"],"params":{"color":"#ff0000","lineweight":35}},
            {"id":"4","author":"user","kind":"create","handles":[],"params":{"cmd":"line","new_handles":["~4.0"],
              "items":[{"t":"L","layer":"0","c":3,"p":[0,0,10,0]},{"t":"P","layer":"0","p":[0,0,1,1],"z":true}]}},
            {"id":"5","author":"user","kind":"replace","handles":["2D"],"params":{"cmd":"round_vertex","index":2,"radius":3}},
            {"id":"6","author":"user","kind":"layer","handles":[],"params":{"action":"new","name":"A","role":"thin"}}
        ]}"##,
    )
    .unwrap();
    assert_eq!(body.base_revision.as_deref(), Some("abc"));
    let kinds: Vec<&str> = body.ops.iter().map(|op| op.act.kind()).collect();
    assert_eq!(
        kinds,
        ["move", "delete", "set_props", "create", "replace", "layer"]
    );
    let Act::Create(create) = &body.ops[3].act else {
        panic!("{:?}", body.ops[3]);
    };
    assert_eq!(create.items[0].look().color, Some(Paint::Index(3)));
    assert!(matches!(create.items[1], Item::Poly { z: true, .. }));
    let Act::SetProps(props) = &body.ops[2].act else {
        panic!();
    };
    assert_eq!(props.color, Some(Paint::Rgb("#ff0000".to_owned())));
    let back = serde_json::to_value(&body.ops[0]).unwrap();
    assert_eq!(back["kind"], "move");
    assert_eq!(back["params"]["dx"], 1.0);
}
