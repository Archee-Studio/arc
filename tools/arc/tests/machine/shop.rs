use std::fs;
use std::process::Command;

fn verify(name: &str, body: &str) -> (i32, String) {
    let path = crate::place::own(module_path!()).join(format!("shop_{name}.arcl"));
    fs::write(&path, format!("arc 0.1.0\n\n{body}\n")).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("verify")
        .arg(&path)
        .output()
        .unwrap();
    let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    (done.status.code().unwrap(), text)
}

const PRINTER: &str = r#"name = "my printer", size = [220 mm, 220 mm, 250 mm]"#;

fn panel(length: &str, shop: &str) -> String {
    format!(
        "part panel {{\n  body = block {{ length = {length}, width = 180 mm, height = 8 mm }}\n  dfm = {{ shop = {{ {shop} }} }}\n}}"
    )
}

#[test]
fn a_name_and_a_size_are_enough() {
    let (code, text) = verify("fits", &panel("240 mm", PRINTER));
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("dfm size"), "{text}");
    assert!(text.contains("names no process"), "{text}");

    let (code, text) = verify("large", &panel("400 mm", PRINTER));
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("my printer takes 220 x 220 x 250 mm"),
        "{text}"
    );
}

#[test]
fn a_split_design_fits_where_one_piece_did_not() {
    let half = "part half {\n  body = block { length = 200 mm, width = 180 mm, height = 8 mm }\n}";
    let whole = format!(
        "{half}\n\npart panel {{\n  left = half {{}}\n  right = half {{}}\n  join left, right\n  dfm = {{ shop = {{ {PRINTER} }} }}\n}}"
    );
    let (code, text) = verify("split", &whole);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("panel.left: dfm size") && text.contains("panel.right: dfm size"),
        "{text}"
    );
}

#[test]
fn a_rod_across_the_bed_is_named_and_not_failed() {
    let rod = format!(
        "part rod {{\n  body = block {{ length = 290 mm, width = 10 mm, height = 10 mm }}\n  dfm = {{ shop = {{ {PRINTER} }} }}\n}}"
    );
    let (code, text) = verify("rod", &rod);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("only turned on the bed"), "{text}");
}

#[test]
fn a_nozzle_sets_the_thinnest_wall() {
    let cup = |bore: &str| {
        format!(
            "part cup {{\n  body = tube {{ d = 40 mm, bore = {bore}, length = 30 mm }}\n  dfm = {{ shop = {{ process = \"printing\", tool_radius = 0.2 mm }} }}\n}}"
        )
    };
    let (code, text) = verify("cup", &cup("38 mm"));
    assert_eq!(code, 0, "{text}");
    let (code, text) = verify("thin_cup", &cup("39.4 mm"));
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("dfm min_wall"), "{text}");
}

#[test]
fn a_factory_gives_each_part_its_own_machine() {
    let rig = |stock: &str| {
        format!(
            "part plate {{\n  material = \"S355\"\n  body = block {{ length = 900 mm, width = 300 mm, height = 20 mm }}\n  dfm = {{ shop = {{ name = \"mill 2\", size = [1000 mm, 500 mm, 500 mm], materials = [{stock}] }} }}\n}}\n\npart cap {{\n  material = \"PLA\"\n  body = block {{ length = 100 mm, width = 100 mm, height = 10 mm }}\n}}\n\npart rig {{\n  base = plate {{}}\n  cap = cap {{}}\n  join base, cap\n  dfm = {{ shop = {{ name = \"printer\", size = [220 mm, 220 mm, 250 mm], materials = [\"pla\"], tolerance = 0.2 mm }} }}\n}}"
        )
    };
    let (code, text) = verify("rig", &rig("\"S355\", \"6061\""));
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("printer holds 0.2 mm"), "{text}");
    let (code, text) = verify("rig_stock", &rig("\"6061\""));
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("made of S355 and mill 2 has 6061"), "{text}");
}

#[test]
fn a_size_that_cannot_be_is_refused() {
    let (code, text) = verify("zero", &panel("9 mm", "size = [0 mm, 9 mm, 9 mm]"));
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("above zero"), "{text}");
}
