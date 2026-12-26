use arc_design::{Library, Parsed, Quantity, Value, design};
use std::cell::Cell;

#[test]
fn shared_imports_load_once_and_cycles_report_the_closing_edge() {
    let count = Cell::new(0);
    let (library, reports) = Library::open("root.arcl", &|path| {
        let body = match path {
            "root.arcl" => "use left\nuse right\npart root {}",
            "left.arcl" => "use shared\npart left {}",
            "right.arcl" => "use shared\npart right {}",
            "shared.arcl" => {
                count.set(count.get() + 1);
                "use root\npart shared {}"
            }
            _ => return None,
        };
        Some(Parsed::new(path, format!("arc 0.1.0\n{body}\n")))
    });
    assert_eq!(count.get(), 1);
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].file, "shared.arcl");
    assert_eq!(reports[0].line, 2);
    assert!(reports[0].message.contains("uses this file too"));
    assert_eq!(library.find(1, "shared"), Some((0, 0)));
    assert_eq!(library.find(2, "shared"), Some((0, 0)));
    assert_eq!(library.find(library.root(), "shared"), None);
}

#[test]
fn grouped_references_count_once_per_row() {
    let text = "arc 0.1.0\r\n// 🔩\r\npart shaft {\r\nin d = 20 mm assumed \"stock\"\r\nlet r = d / 2\r\nbar = cylinder { d = d, length = 40 mm }\r\n}\r\n";
    let lib = Library::load("shaft.arcl", &|_| Some(text.to_owned())).unwrap();
    let (mut model, _) = design(&lib, None).unwrap();
    assert_eq!(model.origins[0].line, 4);
    let mut ground = model.origins[0].clone();
    let mut zero = Quantity::plain(0.0);
    ground.value = Value::Number(zero.clone());
    model.origins = vec![ground.clone()];
    ground.path = "second.d".into();
    zero.worked = false;
    zero.base = -0.0;
    ground.value = Value::Number(zero);
    model.origins.push(ground.clone());
    ground.path = "third.d".into();
    ground.value = Value::Number(Quantity::plain(1.0));
    model.origins.push(ground.clone());
    ground.path = "second.d".into();
    model.origins.push(ground);
    let refs = ["shaft.d", "second.d", "shaft.d", "third.d"].map(str::to_owned);
    let result = model.assumptions(&[&refs, &refs[1..2]]);
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].paths, ["shaft.d", "second.d"]);
    assert_eq!(result[0].checks, 2);
    assert!(result[0].values > 0);
    assert_eq!(result[1].checks, 2);
    assert_eq!(result[1].values, 0);
}
