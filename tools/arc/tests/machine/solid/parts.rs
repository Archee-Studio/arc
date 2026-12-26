use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(args: &[&str]) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}

fn design(name: &str, uses: &str, body: &str) -> String {
    let path: PathBuf = crate::place::own(module_path!()).join(format!("{name}.arcl"));
    let shelf: String = uses
        .split(' ')
        .map(|file| format!("use std/{file}\n"))
        .collect();
    let text = format!("arc 0.1.0\n\n{shelf}\npart {name} {{\n{body}\n}}\n");
    fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_owned()
}

fn measured(file: &str, path: &str, name: &str) -> f64 {
    let (pass, text) = run(&["read", file, &format!("{path}.{name}"), "--json"]);
    assert!(pass, "{text}");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    rows[0]["value"].as_f64().unwrap()
}

const CUBE: &str = "  body = block { length = 40 mm, width = 40 mm, height = 40 mm }\n";
const PLATE: &str = "  body = block { length = 60 mm, width = 40 mm, height = 20 mm }\n";

fn weigh(group: &str, uses: &str, host: &str, place: &str, rows: &[(&str, f64)]) {
    for (index, (call, wanted)) in rows.iter().enumerate() {
        let name = format!("{group}{index}");
        let join = if host.is_empty() {
            String::new()
        } else {
            format!("\n  join a {place}")
        };
        let file = design(&name, uses, &format!("{host}  a = {call}{join}"));
        let (pass, text) = run(&["verify", &file]);
        assert!(
            pass || text.contains("strength not proven"),
            "{call}\n{text}"
        );
        let found = measured(&file, &name, "volume");
        assert!(
            (found / wanted - 1.0).abs() < 2e-3,
            "{call}: {found} cm^3, worked by hand {wanted}"
        );
    }
}

#[test]
fn fasteners_hold_the_material_worked_by_hand() {
    let uses = "bolt screw hole";
    let alone = [
        ("bolt { size = \"M10\", length = 40 mm }", 4.545_83),
        ("stud { size = \"M10\", length = 40 mm }", 4.094_02),
        (
            "spring_washer { size = \"M10\", standard = \"GOST 6402\" }",
            0.237_98,
        ),
        ("socket_screw { size = \"M10\", length = 30 mm }", 4.068_87),
        ("cheese_screw { size = \"M10\", length = 30 mm }", 3.422_24),
        (
            "countersunk_screw { size = \"M10\", length = 30 mm }",
            2.580_21,
        ),
        ("grub_screw { size = \"M10\", length = 20 mm }", 1.411_57),
        ("cotter { d = 5 mm, length = 40 mm }", 0.409_82),
    ];
    weigh("fastener", uses, "", "", &alone);
    let cuts = [
        ("tapped_hole { size = \"M10\", thread = 20 mm }", 62.109_29),
        (
            "tapped_through_hole { size = \"M10\", depth = 40 mm }",
            60.858_41,
        ),
        (
            "countersink { d = 10 mm, depth = 40 mm, head_d = 18 mm }",
            60.540_06,
        ),
    ];
    weigh("drilled", uses, CUBE, "in body.top { at = 20 mm }", &cuts);
}

#[test]
fn keys_and_their_slots_hold_the_material_worked_by_hand() {
    let alone = [
        ("gib_key { d = 30 mm, length = 50 mm }", 3.295_75),
        ("woodruff_key { d = 38 mm }", 3.066_89),
    ];
    weigh("wedge", "key", "", "", &alone);
    let middle = [("woodruff_keyway { d = 38 mm }", 45.852_76)];
    weigh("moon", "key", PLATE, "in body.top { at = 30 mm }", &middle);
    let edge = [("taper_keyway { d = 30 mm, length = 50 mm }", 46.299_47)];
    weigh("slope", "key", PLATE, "in body.top { at = 10 mm }", &edge);
}

#[test]
fn a_spline_shaft_fills_its_hub() {
    let body = "  body = cylinder { d = 48 mm, length = 50 mm }\n  cut = spline { size = \"8x42x48\", length = 50 mm }\n  join cut in body.start\n";
    let file = design("splined", "spline", body);
    assert!((measured(&file, "splined", "volume") / 78.892 - 1.0).abs() < 1e-3);
    let body = "  a = shank {}\n  b = sleeve {}\n  join b on a\n}\n\npart shank {\n  body = cylinder { d = 48 mm, length = 50 mm }\n  cut = spline { size = \"8x42x48\", length = 50 mm }\n  join cut in body.start\n}\n\npart sleeve {\n  body = cylinder { d = 80 mm, length = 50 mm }\n  cut = hub_spline { size = \"8x42x48\", length = 50 mm }\n  join cut on body";
    let (pass, text) = run(&["verify", &design("mated", "spline", body)]);
    assert!(pass, "{text}");
}

#[test]
fn every_key_sits_in_its_shaft_and_hub() {
    let seats = [
        (
            "key { d = 30 mm, length = 30 mm }",
            "keyway { d = 30 mm, length = 30 mm }",
            "hub_keyway { d = 30 mm, length = 40 mm }",
            8,
        ),
        (
            "woodruff_key { d = 30 mm }",
            "woodruff_keyway { d = 30 mm }",
            "hub_woodruff_keyway { d = 30 mm, length = 40 mm }",
            25,
        ),
        (
            "gib_key { d = 30 mm, length = 40 mm }",
            "taper_keyway { d = 30 mm, length = 55 mm }",
            "hub_taper_keyway { d = 30 mm, length = 40 mm }",
            5,
        ),
    ];
    for (index, (key, slot, groove, at)) in seats.iter().enumerate() {
        let name = format!("seat{index}");
        let body = format!(
            "  a = axle {{}}\n  b = wheel {{}}\n  k = {key}\n  join b on a {{ at = 5 mm }}\n  join k in a.body.side {{ at = {at} mm, lift = k.proud }}\n}}\n\npart axle {{\n  body = cylinder {{ d = 30 mm, length = 60 mm }}\n  slot = {slot}\n  join slot in body.side {{ at = {at} mm }}\n}}\n\npart wheel {{\n  body = tube {{ d = 60 mm, bore = 30 mm, length = 40 mm }}\n  slot = {groove}\n  join slot on body"
        );
        let (pass, text) = run(&["verify", &design(&name, "key", &body)]);
        assert!(
            !pass && text.contains("strength not proven"),
            "{key}\n{text}"
        );
    }
}

#[test]
fn plain_words_find_the_part() {
    for (words, wanted) in [
        ("socket screw", "socket_screw"),
        ("allen screw", "socket_screw"),
        ("grub screw", "grub_screw"),
        ("set screw", "grub_screw"),
        ("split pin", "cotter"),
        ("half moon key", "woodruff_key"),
        ("spline shaft", "spline"),
    ] {
        let asked: Vec<&str> = std::iter::once("search").chain(words.split(' ')).collect();
        let (pass, text) = run(&asked);
        let found = text
            .lines()
            .any(|line| line.starts_with(&format!("{wanted} {{")));
        assert!(pass && found, "{words}: {text}");
    }
}

#[test]
fn gears_belts_bearings_and_couplings_hold_together() {
    for (index, (file, call)) in [
        ("bevel", "bevel_pair { module = 4 mm, pinion_teeth = 20, wheel_teeth = 40, pinion_bore = 25 mm, wheel_bore = 35 mm }"),
        ("worm", "worm_pair { module = 4 mm, teeth = 30, seat_d = 25 mm, bore = 35 mm }"),
        ("coupling", "flange_coupling { d = 40 mm }"),
        ("coupling", "jaw_coupling { d = 32 mm }"),
        ("pulley", "pulley { section = \"B\", d = 180 mm, grooves = 3, bore = 38 mm, web = 14 mm }"),
        ("chain", "sprocket { pitch = 19.05 mm, teeth = 23, bore = 30 mm }"),
        ("lead", "lead_nut { size = \"Tr40x7\", outside = 70 mm, length = 60 mm, starts = 2 }"),
        ("motor", "foot_motor { frame = \"132M\" }"),
        ("motor", "flange_motor { frame = \"56\" }"),
        ("spring", "spring { wire = 4 mm, d = 30 mm, coils = 6, length = 70 mm }"),
        ("bearing", "angular_bearing { size = \"7208 AC\" }"),
        ("bearing", "thrust_bearing { size = \"51208\" }"),
        ("roller", "taper_bearing { size = \"30208\" }"),
        ("roller", "cylinder_bearing { size = \"NU208\" }"),
        ("locknut", "lock_nut { d = 30 mm }"),
        ("accessory", "dipstick { depth = 80 mm }"),
        ("accessory", "inspection_cover {}"),
    ]
    .iter()
    .enumerate()
    {
        let body = format!("  body = {call}");
        let (pass, text) = run(&["verify", &design(&format!("set{index}"), file, &body)]);
        assert!(
            text.contains(" 0 clashes") && (pass || text.contains("strength not proven")),
            "{call}\n{text}"
        );
    }
}

#[test]
fn equal_seats_with_a_fit_each_show_their_size() {
    for (name, scale, fit, seen) in [
        ("seats_full", "1", " k6", 2),
        ("seats_half", "0.5", " k6", 2),
        ("seats_plain", "1", "", 1),
    ] {
        let body = format!(
            "  cad = {{ sheet = \"A3\", scale = {scale} }}\n  a = cylinder {{ d = 30 mm{fit}, length = 48 mm }}\n  b = cylinder {{ d = 40 mm, length = 10 mm }}\n  c = cylinder {{ d = 30 mm{fit}, length = 38 mm }}\n  join a, b, c"
        );
        let file = design(name, "spline", &body);
        let out = file.replace(".arcl", ".svg");
        let (pass, text) = run(&["render", &file, "--to", "svg", "-o", &out]);
        assert!(pass, "{text}");
        let sheet = std::fs::read_to_string(&out).unwrap();
        let found = sheet.matches(&format!("30{fit}")).count();
        assert_eq!(found, seen, "{name}");
    }
}

#[test]
fn paired_sheet_matches_separate_exports() {
    let file = design("paired", "key", PLATE);
    let base = Path::new(&file);
    let out = base.with_extension("shop.dxf");
    let args = ["render", &file, "--part", "paired"];
    let (pass, text) =
        run(&[&args[..], &["--to", "dxf,pdf", "-o", out.to_str().unwrap()]].concat());
    assert!(pass, "{text}");
    for kind in ["dxf", "pdf"] {
        let single = base.with_extension(kind);
        let (pass, text) =
            run(&[&args[..], &["--to", kind, "-o", single.to_str().unwrap()]].concat());
        assert!(pass, "{text}");
        let bytes = fs::read(single).unwrap();
        assert!(!bytes.is_empty());
        assert_eq!(bytes, fs::read(out.with_extension(kind)).unwrap());
    }
    let (pass, _) = run(&[&args[..], &["--to", "dxf,pdf", "--view", "front"]].concat());
    assert!(!pass);
}

fn diagonal_outline_count(svg: &str) -> usize {
    let parse_pair = |s: &str| {
        let mut parts = s.split_whitespace();
        let x: f64 = parts.next()?.parse().ok()?;
        let y: f64 = parts.next()?.trim_end_matches("\"/>").parse().ok()?;
        Some((x, y))
    };
    let end_pair = |s: &str| {
        let nums: Vec<f64> = s
            .split_whitespace()
            .filter_map(|tok| tok.trim_end_matches("\"/>").parse().ok())
            .collect();
        let n = nums.len();
        (n >= 2).then(|| (nums[n - 2], nums[n - 1]))
    };
    svg.lines()
        .filter(|line| {
            let Some(rest) = line.strip_prefix("<path class=\"o\" d=\"M") else {
                return false;
            };
            let (a, b) = if let Some((a, b)) = rest.split_once('L') {
                (parse_pair(a), parse_pair(b))
            } else if let Some((a, b)) = rest.split_once('A')
                && !b.contains(['A', 'L'])
            {
                (parse_pair(a), end_pair(b))
            } else {
                return false;
            };
            matches!((a, b), (Some((x0, y0)), Some((x1, y1))) if (x1 - x0).abs() > 1.0 && (y1 - y0).abs() > 1.0)
        })
        .count()
}

#[test]
fn din127_spring_washer_verifies_and_shows_diagonal_split() {
    for size in [
        "M6", "M8", "M10", "M12", "M14", "M16", "M18", "M20", "M22", "M24",
    ] {
        let name = format!("din127_{size}");
        let body = format!(
            "  plain = washer {{ size = \"{size}\" }}\n  lock = spring_washer {{ size = \"{size}\" }}\n  join lock on plain {{ at = 10 mm }}"
        );
        let file = design(&name, "bolt", &body);
        let (pass, text) = run(&["verify", &file]);
        assert!(pass && text.contains("0 clashes"), "{size}\n{text}");
        let plain_od = measured(&file, &name, "plain.d");
        let spring_od = measured(&file, &name, "lock.d");
        assert!(
            spring_od < plain_od,
            "{size}: spring OD {spring_od} must be narrower than plain OD {plain_od}"
        );
        let plain_t = measured(&file, &name, "plain.thick");
        let spring_t = measured(&file, &name, "lock.thick");
        assert!(
            spring_t >= plain_t,
            "{size}: spring thickness {spring_t} must be >= plain thickness {plain_t}"
        );
    }
    for (name, body) in [
        (
            "din127_svg",
            "  cad = { views = [\"front\", \"top\", \"left\"] }\n  lock = spring_washer { size = \"M12\" }",
        ),
        (
            "din127_vert",
            "  cad = { views = [\"front\", \"top\", \"left\"], hidden = false }\n  base = block { length = 40 mm, width = 40 mm, height = 10 mm }\n  lock = spring_washer { size = \"M12\" }\n  join lock on base.top { at = 20 mm }",
        ),
    ] {
        let file = design(name, "bolt", body);
        let out = file.replace(".arcl", ".svg");
        let (pass, text) = run(&["render", &file, "--to", "svg", "-o", &out]);
        assert!(pass, "{name}\n{text}");
        let svg = fs::read_to_string(&out).unwrap();
        assert!(
            diagonal_outline_count(&svg) >= 2,
            "{name}: expected diagonal split lines in elevation SVG:\n{svg}"
        );
    }
    for view in ["front", "left"] {
        for (tag, face) in [("top", "base.top"), ("bot", "base.bottom")] {
            let name = format!("din127_{tag}_{view}");
            let body = format!(
                "  cad = {{ views = [\"{view}\"], hidden = false }}\n  base = block {{ length = 40 mm, width = 40 mm, height = 10 mm }}\n  lock = spring_washer {{ size = \"M16\" }}\n  join lock on {face} {{ at = 20 mm }}"
            );
            let file = design(&name, "bolt", &body);
            let out = file.replace(".arcl", ".svg");
            let (pass, text) = run(&["render", &file, "--to", "svg", "-o", &out]);
            assert!(pass, "{name}\n{text}");
            let svg = fs::read_to_string(&out).unwrap();
            assert!(
                diagonal_outline_count(&svg) >= 2,
                "{name}: missing split slash:\n{svg}"
            );
        }
    }
}

#[test]
fn spotface_verifies_volume_and_renders() {
    let boss = "  body = block { length = 60 mm, width = 50 mm, height = 40 mm }\n";
    let explicit = std::f64::consts::FRAC_PI_4 * (37.0_f64.powi(2) * 2.0 + 21.0_f64.powi(2) * 28.0);
    let default_cut =
        std::f64::consts::FRAC_PI_4 * (26.0_f64.powi(2) * 2.0 + 13.5_f64.powi(2) * 23.0);
    let block_v = 60.0 * 50.0 * 40.0;
    let rows = [
        (
            "spotface { d = 21 mm, depth = 30 mm, face_d = 37 mm, face_depth = 2 mm }",
            (block_v - explicit) / 1000.0,
        ),
        (
            "spotface { d = 13.5 mm, depth = 25 mm, face_d = 26 mm }",
            (block_v - default_cut) / 1000.0,
        ),
    ];
    weigh("spot", "hole", boss, "in body.top { at = 30 mm }", &rows);
    let body = format!(
        "{boss}  cut = spotface {{ d = 21 mm, depth = 30 mm, face_d = 37 mm, face_depth = 2 mm }}\n  join cut in body.top {{ at = 30 mm }}"
    );
    let file = design("spot_svg", "hole", &body);
    let out = file.replace(".arcl", ".svg");
    let (pass, text) = run(&["render", &file, "--to", "svg", "-o", &out]);
    assert!(pass, "{text}");
    assert!(fs::read_to_string(&out).unwrap().contains("<svg"));
}

#[test]
fn gasket_and_sealing_ring_verify_volumes_and_render() {
    let solid = 100.0 * 80.0 * 1.5 / 1000.0;
    let windowed =
        (150.0 * 100.0 - 100.0 * 75.0 - 4.0 * std::f64::consts::FRAC_PI_4 * 9.0_f64.powi(2)) * 1.5
            / 1000.0;
    let rows = [
        ("flat_gasket { length = 100 mm, width = 80 mm }", solid),
        (
            "flat_gasket { length = 150 mm, width = 100 mm, inner_length = 100 mm, inner_width = 75 mm, hole_d = 9 mm, hole_left = [12.5 mm, 137.5 mm], hole_front = [6.5 mm, 93.5 mm], material = \"Cao su\" }",
            windowed,
        ),
        (
            "sealing_ring { d = 30 mm, bore = 20.5 mm, thick = 2 mm }",
            std::f64::consts::FRAC_PI_4 * (30.0_f64.powi(2) - 20.5_f64.powi(2)) * 2.0 / 1000.0,
        ),
        (
            "sealing_ring { d = 24 mm, bore = 16.5 mm }",
            std::f64::consts::FRAC_PI_4 * (24.0_f64.powi(2) - 16.5_f64.powi(2)) * 1.5 / 1000.0,
        ),
    ];
    weigh("gask", "gasket", "", "", &rows);
    let body = "  cad = { views = [\"front\", \"top\", \"left\"] }\n  seal = flat_gasket { length = 120 mm, width = 80 mm, inner_length = 80 mm, inner_width = 50 mm, hole_d = 9 mm, hole_left = [15 mm, 105 mm], hole_front = [10 mm, 70 mm] }\n  ring = sealing_ring { d = 30 mm, bore = 20.5 mm, thick = 1.5 mm }\n  join ring on seal.sheet.top { at = 60 mm, lift = 5 mm }";
    let file = design("gask_svg", "gasket", body);
    let out = file.replace(".arcl", ".svg");
    let (pass, text) = run(&["render", &file, "--to", "svg", "-o", &out]);
    assert!(pass, "{text}");
    assert!(fs::read_to_string(&out).unwrap().contains("<svg"));
}

fn diagonal_thin_count(svg: &str) -> usize {
    svg.lines()
        .filter(|line| {
            let Some(rest) = line.strip_prefix("<path class=\"t\" d=\"M") else {
                return false;
            };
            let Some((a, b)) = rest.split_once('L') else {
                return false;
            };
            let parse = |s: &str| {
                let mut parts = s.split_whitespace();
                let x: f64 = parts.next()?.parse().ok()?;
                let y: f64 = parts.next()?.trim_end_matches("\"/>").parse().ok()?;
                Some((x, y))
            };
            matches!(
                (parse(a), parse(b)),
                (Some((x0, y0)), Some((x1, y1))) if (x1 - x0).abs() > 0.5 && (y1 - y0).abs() > 0.5
            )
        })
        .count()
}

#[test]
fn vent_and_dipstick_sizes_verify_and_render_knurls() {
    for size in ["M10", "M12", "M16", "M20", "M24"] {
        let name = format!("vent_{size}");
        let body = format!("  breather = vent {{ size = \"{size}\" }}");
        let file = design(&name, "accessory", &body);
        let (pass, text) = run(&["verify", &file]);
        assert!(pass && text.contains(" 0 clashes"), "{size}\n{text}");
        let out = file.replace(".arcl", ".svg");
        let (pass, text) = run(&["render", &file, "--to", "svg", "-o", &out]);
        assert!(pass, "{size}\n{text}");
        let svg = fs::read_to_string(&out).unwrap();
        assert!(
            diagonal_thin_count(&svg) >= 4,
            "{size}: expected diamond knurl diagonal strokes in vent SVG"
        );
    }
    let vent_body =
        "  cad = { views = [\"front\", \"section_top\"] }\n  breather = vent { size = \"M16\" }";
    let vent_file = design("vent_knurl_sec", "accessory", vent_body);
    let vent_svg_path = vent_file.replace(".arcl", ".svg");
    let (pass, text) = run(&["render", &vent_file, "--to", "svg", "-o", &vent_svg_path]);
    assert!(pass, "{text}");
    let vent_svg = fs::read_to_string(&vent_svg_path).unwrap();
    assert!(
        diagonal_thin_count(&vent_svg) >= 4,
        "expected diamond knurl lines on vent cap:\n{vent_svg}"
    );

    for (size, depth) in [("M12x1.25", 80), ("M16x1.5", 90), ("M20x1.5", 100)] {
        let safe = size.replace('.', "_");
        let name = format!("stick_{safe}");
        let body = format!("  gauge = dipstick {{ size = \"{size}\", depth = {depth} mm }}");
        let file = design(&name, "accessory", &body);
        let (pass, text) = run(&["verify", &file]);
        assert!(pass && text.contains(" 0 clashes"), "{size}\n{text}");
    }
    let stick_body = "  cad = { views = [\"front\", \"left\"] }\n  gauge = dipstick { size = \"M16x1.5\", depth = 90 mm }";
    let stick_file = design("stick_knurl", "accessory", stick_body);
    let stick_svg_path = stick_file.replace(".arcl", ".svg");
    let (pass, text) = run(&["render", &stick_file, "--to", "svg", "-o", &stick_svg_path]);
    assert!(pass, "{text}");
    let stick_svg = fs::read_to_string(&stick_svg_path).unwrap();
    assert!(
        diagonal_thin_count(&stick_svg) >= 8,
        "expected diamond knurl lines on dipstick handle and tip band:\n{stick_svg}"
    );
}
