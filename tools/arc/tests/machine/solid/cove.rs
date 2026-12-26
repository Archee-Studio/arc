use std::f64::consts::{FRAC_PI_4, PI, TAU};

use arc_design::{Library, design};
use arc_solid::{Body, V3};
use arc_syntax::Report;

const PLATE: &str = "plate = block { length = 120 mm, width = 80 mm, height = 12 mm }";

fn made(lines: &str) -> Result<Vec<Body>, Vec<Report>> {
    let text = format!("arc 0.1.0\n\npart casting {{\n{lines}\n}}\n");
    let reader = |path: &str| (path == "p.arcl").then(|| text.clone());
    let library = Library::load("p.arcl", &reader)?;
    design(&library, None).map(|(_, bodies)| bodies)
}

fn volume(body: &Body) -> f64 {
    let step = 0.1;
    let around = body.bounds().unwrap();
    let size = around.size();
    let mut total = 0.0;
    let mut x = step / 2.0;
    while x < size.x {
        let mut y = step / 2.0;
        while y < size.y {
            let from = around.low + V3::new(x, y, -1.0);
            total += body
                .spans(from, V3::Z)
                .iter()
                .map(|(a, b)| b - a)
                .sum::<f64>();
            y += step;
        }
        x += step;
    }
    total * step * step
}

fn filled(lines: &str, size: &str) -> f64 {
    let sharp = made(&lines.replace(size, "")).unwrap();
    let cast = made(lines).unwrap();
    let ([sharp], [cast]) = (sharp.as_slice(), cast.as_slice()) else {
        panic!("not one body: {} {}", sharp.len(), cast.len());
    };
    volume(cast) - volume(sharp)
}

fn near(found: f64, wanted: f64) {
    assert!((found / wanted - 1.0).abs() < 5e-3, "{found} {wanted}");
}

fn area(r: f64) -> f64 {
    r * r * (1.0 - FRAC_PI_4)
}

fn centre(r: f64) -> f64 {
    r * (FRAC_PI_4.mul_add(4.0 / (3.0 * PI) - 1.0, 0.5)) / (1.0 - FRAC_PI_4)
}

fn refused(lines: &str, words: &[&str]) {
    let reports = made(&format!("{PLATE}\n{lines}")).unwrap_err();
    let text = format!("{reports:?}");
    assert!(words.iter().all(|word| text.contains(word)), "{text}");
}

#[test]
fn a_boss_a_foot_and_a_rib_gain_what_the_hand_sums_say() {
    let boss = format!(
        "{PLATE}\nboss = cylinder {{ d = 30 mm, length = 25 mm, view = \"top\" }}
join boss on plate.top {{ left = 60 mm, front = 40 mm, round = 5 mm }}"
    );
    near(
        filled(&boss, ", round = 5 mm"),
        TAU * (15.0 + centre(5.0)) * area(5.0),
    );
    let foot = format!(
        "{PLATE}\nfoot = block {{ length = 40 mm, width = 30 mm, height = 20 mm }}
join foot on plate.bottom {{ centred = true, round = 5 mm }}"
    );
    near(
        filled(&foot, ", round = 5 mm"),
        TAU.mul_add(centre(5.0), 140.0) * area(5.0),
    );
    let rib = "wall = block { length = 160 mm, width = 10 mm, height = 150 mm }
shelf = block { length = 160 mm, width = 100 mm, height = 10 mm }
join shelf on wall { back = 0 mm, bottom = 0 mm, round = 4 mm }
rib = extrude { length = 8 mm, view = \"left\", outline = [[0 mm, 0 mm], [60 mm, 0 mm], [0 mm, 60 mm]] }
join rib on wall.front, shelf.top { centred = true, round = 4 mm }";
    let long: f64 = 152.0 + 4.0 * 56.0 - 2.0 * 12.0;
    let corners = 2.0 * PI.mul_add(-64.0 / 6.0, 64.0);
    let ends = 4.0 * (PI / 2.0) * centre(4.0) * area(4.0);
    let toes = 2.0 * 8.0 * 16.0 * ((PI / 8.0).tan() - PI / 8.0);
    near(
        filled(rib, ", round = 4 mm"),
        long.mul_add(area(4.0), corners + ends + toes),
    );
}

#[test]
fn a_round_stops_where_the_sides_are_flush_and_fills_either_way_up() {
    let foot = format!(
        "{PLATE}\nfoot = block {{ length = 40 mm, width = 30 mm, height = 20 mm }}
join foot on plate.top {{ left = 0 mm, front = 0 mm, round = 5 mm }}"
    );
    near(
        filled(&foot, ", round = 5 mm"),
        (PI / 2.0).mul_add(centre(5.0), 70.0) * area(5.0),
    );
    let post = format!(
        "post = cylinder {{ d = 30 mm, length = 40 mm, view = \"top\" }}\n{PLATE}
join plate on post.top {{ centred = true, round = 5 mm }}"
    );
    near(
        filled(&post, ", round = 5 mm"),
        TAU * (15.0 + centre(5.0)) * area(5.0),
    );
}

#[test]
fn a_joint_too_small_for_the_round_names_the_largest_that_fits() {
    let boss = "boss = cylinder { d = 30 mm, length = 25 mm, view = \"top\" }";
    refused(
        &format!("{boss}\njoin boss on plate.top {{ left = 19 mm, front = 40 mm, round = 8 mm }}"),
        &["ends too near", "largest that fits is 4 mm"],
    );
    let foot = "foot = block { length = 40 mm, width = 30 mm, height = 6 mm }";
    refused(
        &format!("{foot}\njoin foot on plate.top {{ centred = true, round = 8 mm }}"),
        &["too low", "largest that fits is 6 mm"],
    );
    let fork = "fork = extrude { length = 20 mm, view = \"top\", outline = [[0 mm, 0 mm], [40 mm, 0 mm], [40 mm, 40 mm], [26 mm, 40 mm], [26 mm, 15 mm], [14 mm, 15 mm], [14 mm, 40 mm], [0 mm, 40 mm]] }";
    refused(
        &format!("{fork}\njoin fork on plate.top {{ centred = true, round = 8 mm }}"),
        &["too narrow", "largest that fits is 6 mm"],
    );
}

#[test]
fn a_round_is_refused_where_nothing_can_be_filled() {
    let hole = "hole = cylinder { d = 30 mm, length = 40 mm, cut = true }";
    refused(
        &format!("{hole}\njoin hole in plate.top {{ centred = true, round = 5 mm }}"),
        &["takes material away"],
    );
    let hub = "hub = cylinder { d = 60 mm, length = 80 mm, view = \"top\" }
join hub on plate.top { centred = true }
boss = cylinder { d = 20 mm, length = 25 mm }
join boss on hub.side { at = 40 mm, round = 5 mm }";
    refused(hub, &["no open inner corner", "flat face"]);
}

#[test]
fn edges_named_by_their_faces_match_the_hand_sums() {
    let block = "base = block { length = 40 mm, width = 30 mm, height = 20 mm }";
    let taken = |line: &str| {
        let sharp = volume(&made(block).unwrap()[0]);
        sharp - volume(&made(&format!("{block}\n{line}")).unwrap()[0])
    };
    near(
        taken("one = fillet { r = 5 mm, edges = [\"base.top base.front\"] }"),
        area(5.0) * 40.0,
    );
    near(
        taken("four = chamfer { size = [4 mm, 2 mm], edges = [\"base vertical\"] }"),
        4.0 * 4.0 * 20.0,
    );
    let r: f64 = 4.0;
    let (a, b, c) = (32.0, 22.0, 12.0);
    let slabs = 2.0 * r * (a * b + b * c + c * a);
    let rounded = a * b * c + slabs + PI * r * r * (a + b + c) + 4.0 / 3.0 * PI * r.powi(3);
    near(
        taken("all = fillet { r = 4 mm, edges = [\"base\"] }"),
        24000.0 - rounded,
    );
    let pocket = "pocket = extrude { length = 8 mm, cut = true, outline = [[0 mm, 0 mm, 5 mm], [24 mm, 0 mm, 5 mm], [24 mm, 16 mm, 5 mm], [0 mm, 16 mm, 5 mm]] }\njoin pocket in base.top { left = 8 mm, front = 7 mm }";
    let floor = "floor = fillet { r = 2 mm, edges = [\"pocket level inner\"] }";
    let run = 2.0 * (14.0 + 6.0) + TAU * (5.0 - centre(2.0));
    let milled = |more: &str| volume(&made(&format!("{block}\n{pocket}\n{more}")).unwrap()[0]);
    near(milled(floor) - milled(""), area(2.0) * run);
}

#[test]
fn an_edge_that_does_not_fit_says_what_does() {
    refused(
        "all = fillet { r = 9 mm, edges = [\"plate\"] }",
        &["9 mm does not fit", "largest that fits is 6 mm"],
    );
    refused(
        "bar = cylinder { d = 20 mm, length = 60 mm }\njoin bar on plate.top { left = 40 mm, front = 40 mm }\npipe = cylinder { d = 10 mm, length = 30 mm }\njoin pipe on bar.side { at = 30 mm, lift = -2 mm }\nsoft = fillet { r = 2 mm, edges = [\"pipe.side bar.side\"] }",
        &["neither straight nor a circle"],
    );
}

#[test]
fn a_drafted_block_and_its_pocket_match_the_hand_sums() {
    let lean = 3_f64.to_radians().tan();
    let sum = |a: f64, b: f64, h: f64| {
        (4.0 * lean * lean).mul_add(h.powi(3) / 3.0, h * a * b - (a + b) * lean * h * h)
    };
    let block = "base = block { length = 40 mm, width = 30 mm, height = 20 mm, draft = 3 deg, pull = \"up\" }";
    let pocket = "pocket = block { length = 24 mm, width = 16 mm, height = 12 mm, draft = 3 deg, pull = \"up\", cut = true }\njoin pocket in base.top { centred = true }";
    near(volume(&made(block).unwrap()[0]), sum(40.0, 30.0, 20.0));
    let milled = made(&format!("{block}\n{pocket}")).unwrap();
    near(
        volume(&milled[0]),
        sum(40.0, 30.0, 20.0) - sum(24.0, 16.0, 12.0),
    );
    refused(
        "thin = block { length = 40 mm, width = 4 mm, height = 40 mm, draft = 3 deg, pull = \"up\" }\njoin thin on plate.top { centred = true }",
        &["draft closes the shape", "largest that fits is 2.8 deg"],
    );
}
