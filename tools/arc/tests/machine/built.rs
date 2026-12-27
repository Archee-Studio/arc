use std::fs;
use std::process::Command;

fn arc(args: &[&str]) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}

fn save(name: &str, body: &str) -> String {
    let path = crate::place::own(module_path!()).join(format!("{name}.arcl"));
    fs::write(&path, format!("arc 0.1.0\n\n{body}")).unwrap();
    path.to_str().unwrap().to_owned()
}

fn three(more: &str) -> String {
    format!(
        "use std/casing\nuse std/gearbox\n\npart three {{\n  size = casing_size {{\n    first = {{ at = 0 mm, outside = 72 mm, room = 45 mm }}\n    second = {{ at = 170 mm, outside = 90 mm, room = 130 mm }}\n    third = {{ at = 480 mm, outside = 180 mm, room = 330 mm }}\n    inside = 160 mm{more}\n  }}\n  box = split_housing {{ size = size }}\n  wheel = tube {{ d = 240 mm, bore = 50 mm, length = 50 mm }}\n  join wheel on box.base.bore_two {{ at = size.depth + 20 mm }}\n}}\n"
    )
}

#[test]
fn a_pair_above_the_oil_is_refused_until_an_oil_wheel_feeds_it() {
    let dry = save("dry", &three(""));
    let (pass, said) = arc(&["verify", &dry]);
    assert!(!pass, "{said}");
    assert!(
        said.contains("the mesh of the smaller pair of wheels gets no oil") && said.contains(" mm"),
        "{said}"
    );
    let fed = save(
        "fed",
        &three(", oiled = { tip = 120 mm, from = 20 mm, wide = 50 mm }"),
    );
    let (_, said) = arc(&["verify", &fed]);
    assert!(
        said.contains(" 0 clashes") && !said.contains("gets no oil"),
        "{said}"
    );
    let (_, said) = arc(&["read", &fed, "size.oilers"]);
    assert!(said.contains("oilers = 1"), "{said}");
}

#[test]
fn each_key_follows_the_seat_it_sits_on() {
    let file = save(
        "keys",
        "use std/casing\nuse std/gearbox\n\npart two {\n  size = casing_size { first = { at = 0 mm, outside = 80 mm, room = 60 mm }, second = { at = 260 mm, outside = 125 mm, room = 180 mm }, inside = 320 mm, seat = 60 mm }\n  box = split_housing { size = size }\n  mid = gear_shaft { housing = size, size = \"6214\", hub = 120 mm, hub_d = 105 mm, next = 100 mm, next_d = 75 mm, from = 15 mm, collar = 20 mm, keys = 1, next_keys = 1 }\n  join mid on box.base.bore_two\n}\n",
    );
    let (_, said) = arc(&["read", &file, "mid.key.name", "mid.next_key.name"]);
    for size in [
        "mid.key.name = \"Key 28 x 16",
        "mid.next_key.name = \"Key 20 x 12",
    ] {
        assert!(said.contains(size), "no key {size}\n{said}");
    }
}

#[test]
fn a_large_gear_is_recessed_from_both_sides_with_holes_right_through() {
    for (name, body) in [("gear", "rim"), ("gear_wheel", "body")] {
        let file = save(
            &format!("blank_{name}"),
            &format!(
                "use std/gear\nuse std/key\n\npart wheel {{\n  body = {name} {{ module = 6 mm, teeth = 106, width = 80 mm, bore = 130 mm }}\n  slot = hub_keyway {{ d = 130 mm, length = 80 mm }}\n  join slot on body.{body}\n}}\n"
            ),
        );
        let (_, said) = arc(&["verify", &file]);
        assert!(
            said.contains(" 0 clashes") && !said.contains("right through"),
            "{name}: {said}"
        );
        let (_, said) = arc(&["read", &file, "body.blank"]);
        assert!(
            said.contains("web = 24 mm")
                && said.contains("web_at = 28 mm")
                && said.contains("holes = 4"),
            "{name}: {said}"
        );
        let out = file.replace(".arcl", ".svg");
        let (pass, said) = arc(&["render", &file, "--to", "svg", "-o", &out]);
        assert!(pass && said.contains(" A2 "), "{name}: {said}");
    }
}

fn along(line: &str) -> f64 {
    let rows: Vec<&str> = line.lines().map(str::trim).collect();
    let of = |code: &str| {
        let row = rows.chunks(2).find(|row| row.first() == Some(&code));
        row.and_then(|row| row.get(1)?.parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    (of("11") - of("10")).abs()
}

fn outlines(name: &str, body: &str) -> (f64, String) {
    let file = save(name, body);
    let out = file.replace(".arcl", ".dxf");
    let (pass, said) = arc(&["render", &file, "--to", "dxf", "-o", &out]);
    assert!(pass, "{said}");
    let text = String::from_utf8_lossy(&fs::read(&out).unwrap()).into_owned();
    let entities = text.split("\nENTITIES").nth(1).unwrap_or("");
    let drawn = entities
        .split("\nLINE\r\n")
        .flat_map(|part| part.split("\nLINE\n"))
        .skip(1);
    let own = drawn.filter(|line| line.lines().take(14).any(|row| row.trim() == "OUTLINE"));
    (own.map(along).sum(), text)
}

#[test]
fn a_cover_turned_round_keeps_every_edge_of_its_cut() {
    let cover = |name: &str, flip: &str| {
        outlines(
            name,
            &format!(
                "use std/support\n\npart asm {{\n  cad = {{ views = [\"section_top\"] }}\n  base = cylinder {{ d = 70 mm, length = 200 mm }}\n  shut = closed_end {{ d = 70 mm, outside = 150 mm, inset = 65 mm, shim = 1 mm, play = 0.15 mm, into = \"iron\" }}\n  join shut.cap.plate on base {{ at = 260 mm{flip} }}\n}}\n"
            ),
        )
        .0
    };
    let straight = cover("straight", "");
    assert!(straight > 100.0, "{straight}");
    let turned = cover("turned", ", flip = true");
    assert!((turned - straight).abs() < 0.1, "{turned} of {straight}");
}

#[test]
fn a_gear_on_its_seat_shows_the_fit_of_both() {
    for name in ["gear", "gear_wheel"] {
        let (_, text) = outlines(
            &format!("seat_{name}"),
            &format!(
                "use std/gear\n\npart asm {{\n  cad = {{ views = [\"section\"] }}\n  shaft = cylinder {{ d = fit(80 mm, \"k6\"), length = 160 mm }}\n  wheel = {name} {{ module = 4 mm, teeth = 90, width = 60 mm, bore = fit(80 mm, \"H7\") }}\n  join wheel on shaft {{ at = 40 mm }}\n}}\n"
            ),
        );
        assert!(text.contains("H7/k6"), "{name} lost its fit");
    }
}
