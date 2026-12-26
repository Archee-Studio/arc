use super::super::{Block, Color, Item, Layer, Look, Mark, Placed, Sheet, Viewport};
use super::strays;
use crate::{BBox, Point};

const AREA: BBox = BBox {
    min: Point::new(0.0, 0.0),
    max: Point::new(100.0, 100.0),
};

fn item(handle: &str, mark: Mark) -> Item {
    Item {
        id: 0,
        look: Look {
            handle: handle.to_owned(),
            layer: 0,
            color: None,
            linetype: None,
            lineweight: None,
            stretch: None,
        },
        mark,
    }
}

fn sheet(items: Vec<Item>) -> Sheet {
    Sheet {
        layers: vec![Layer {
            name: "0".to_owned(),
            color: Color::Index(7),
            linetype: "Continuous".to_owned(),
            lineweight: None,
            off: false,
            locked: false,
        }],
        items,
        ..Sheet::default()
    }
}

fn line(handle: &str, p: [f64; 4]) -> Item {
    item(handle, Mark::Line(p))
}

fn circle(handle: &str, centre: [f64; 2], radius: f64) -> Item {
    item(handle, Mark::Circle { centre, radius })
}

fn arc(handle: &str, radius: f64, angles: [f64; 2]) -> Item {
    let centre = [0.0, 50.0];
    let mark = Mark::Arc {
        centre,
        radius,
        angles,
    };
    item(handle, mark)
}

fn found(was: Vec<Item>, now: Vec<Item>) -> Vec<String> {
    strays(&sheet(was), &sheet(now), Some(AREA))
}

#[test]
fn a_line_that_crosses_the_border_may_change_only_inside() {
    let long = || vec![line("1", [-50.0, 50.0, 80.0, 50.0])];
    assert!(found(long(), long()).is_empty());
    assert!(found(long(), vec![line("1", [-50.0, 50.0, 30.0, 50.0])]).is_empty());
    assert!(found(long(), vec![line("1", [30.0, 50.0, -50.0, 50.0])]).is_empty());
    let halves = vec![
        line("1", [-50.0, 50.0, 20.0, 50.0]),
        line("2", [40.0, 50.0, 80.0, 50.0]),
    ];
    assert!(found(long(), halves).is_empty());
    assert_eq!(
        found(long(), vec![line("1", [-40.0, 50.0, 80.0, 50.0])]),
        ["1"]
    );
    assert_eq!(
        found(long(), vec![line("1", [-50.0, 51.0, 80.0, 51.0])]),
        ["1"]
    );
    assert_eq!(found(long(), Vec::new()), ["1"]);
}

#[test]
fn a_curve_cut_inside_keeps_what_lies_outside() {
    for radius in [20.0, 60.0, 900.0] {
        let whole = vec![arc("1", radius, [90.0, 270.0])];
        let cut = vec![arc("1", radius, [91.0, 270.0])];
        assert_eq!(found(whole, cut), ["1"], "{radius}");
    }
    let whole = vec![arc("1", 40.0, [270.0, 180.0])];
    let cut = vec![arc("1", 40.0, [10.0, 180.0])];
    assert!(found(whole, cut).is_empty());
}

#[test]
fn a_new_item_stays_inside() {
    assert!(found(Vec::new(), vec![circle("1", [50.0, 50.0], 10.0)]).is_empty());
    assert_eq!(
        found(Vec::new(), vec![circle("1", [2.0, 50.0], 10.0)]),
        ["1"]
    );
    assert_eq!(
        found(Vec::new(), vec![circle("1", [150.0, 50.0], 10.0)]),
        ["1"]
    );
}

#[test]
fn a_new_look_counts_wherever_the_item_goes() {
    let mut red = line("1", [-50.0, 50.0, 80.0, 50.0]);
    let plain = red.clone();
    red.look.color = Some(Color::Index(1));
    assert_eq!(found(vec![plain], vec![red]), ["1"]);
    let mut red = line("1", [10.0, 50.0, 80.0, 50.0]);
    let plain = red.clone();
    red.look.color = Some(Color::Index(1));
    assert!(found(vec![plain], vec![red]).is_empty());
}

#[test]
fn a_layer_reaches_the_whole_drawing() {
    let was = sheet(Vec::new());
    let mut now = was.clone();
    now.layers[0].color = Color::Index(1);
    assert_eq!(strays(&was, &now, Some(AREA)), ["layer 0"]);
    let mut more = was.clone();
    more.layers.push(Layer {
        name: "NEW".to_owned(),
        ..was.layers[0].clone()
    });
    assert!(strays(&was, &more, Some(AREA)).is_empty());
}

#[test]
fn a_block_changes_everywhere_it_stands() {
    let bolt = |handle: &str, at: [f64; 2]| {
        let placed = Placed {
            block: "BOLT".to_owned(),
            at,
            scale: [1.0, 1.0],
            rotation: 0.0,
            attribs: Vec::new(),
            array: None,
        };
        item(handle, Mark::Insert(placed))
    };
    let drawn = |radius: f64| {
        let mut own = sheet(vec![bolt("1", [50.0, 50.0]), bolt("2", [250.0, 50.0])]);
        own.blocks = vec![Block {
            name: "BOLT".to_owned(),
            base: None,
            items: vec![circle("9", [0.0, 0.0], radius)],
        }];
        own
    };
    assert!(strays(&drawn(3.0), &drawn(3.0), Some(AREA)).is_empty());
    assert_eq!(strays(&drawn(3.0), &drawn(4.0), Some(AREA)), ["2"]);
}

#[test]
fn a_view_on_a_sheet_carries_the_area_to_the_model() {
    let drawn = |p: [f64; 4]| {
        let mut own = sheet(Vec::new());
        own.model = Some(vec![line("1", p)]);
        own.viewports = vec![Viewport {
            centre: [50.0, 50.0],
            width: 100.0,
            height: 100.0,
            view: [1000.0, 1000.0],
            view_height: 200.0,
            twist: 0.0,
            frozen: Vec::new(),
        }];
        own
    };
    let was = drawn([950.0, 1000.0, 1050.0, 1000.0]);
    assert!(strays(&was, &drawn([950.0, 1000.0, 1090.0, 1000.0]), Some(AREA)).is_empty());
    assert_eq!(
        strays(&was, &drawn([950.0, 1000.0, 1150.0, 1000.0]), Some(AREA)),
        ["1"]
    );
}
