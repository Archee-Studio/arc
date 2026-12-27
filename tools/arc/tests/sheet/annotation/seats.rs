use super::*;

struct Dice(u64);

impl Dice {
    fn roll(&mut self, low: u32, high: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + u32::try_from(self.0 % u64::from(high - low + 1)).unwrap()
    }
}

const SEATED: &str = "arc 0.1.0\n\npart ring {\n  in d = 40 mm\n  body = cylinder { d = d + 30 mm, length = 20 mm }\n  bore = cylinder { d = d, length = 20 mm, cut = true }\n  join bore in body.end\n}\npart bar {\n  in d = 40 mm\n  seat = cylinder { d = fit(d, \"k6\"), length = 60 mm }\n}\n";

fn shafts(dice: &mut Dice) -> (String, Vec<String>, bool) {
    let mut parts = String::from(SEATED);
    parts.push_str(
        "part base {\n  body = block { length = 900 mm, width = 300 mm, height = 40 mm }\n}\n",
    );
    let mut body = String::new();
    let mut owed = Vec::new();
    let mut level = true;
    let even = dice.roll(0, 2) == 0;
    for index in 0..dice.roll(2, 5) {
        let d = 30 + 10 * index + dice.roll(0, 9);
        let (at, across) = (100 + 150 * index, dice.roll(50, 250));
        let flat = ["front", "top"][usize::try_from(dice.roll(0, 1)).unwrap() * usize::from(!even)];
        level &= flat == "front";
        let across = if flat == "front" {
            0
        } else {
            i64::from(across) - 150
        };
        body.push_str(&[
            format!("  b{index} = bar {{ d = {d} mm }}\n"),
            format!("  join b{index}.seat.start on base.body.{flat} {{ at = {at} mm, across = {across} mm }}\n"),
            format!("  r{index} = ring {{ d = {d} mm }}\n"),
            format!("  join r{index}.body on b{index}.seat {{ at = 20 mm }}\n"),
        ]
        .concat());
        owed.push(format!("\u{2300}{d} k6"));
    }
    let views = [
        "\"front\", \"left\"",
        "\"section\", \"top\"",
        "\"front\", \"section_top\"",
    ];
    let pick = usize::try_from(dice.roll(0, 2)).unwrap();
    let sheet =
        ["", ", sheet = \"A3\"", ", sheet = \"A4\""][usize::try_from(dice.roll(0, 2)).unwrap()];
    let seat = dice.roll(0, 1);
    let record = match dice.roll(0, 3) {
        0 => format!(", dims = [{{ diameter = \"b{seat}.seat\" }}]"),
        1 => format!(", dims = [{{ diameter = \"r{seat}.bore\", shift = {{ along = 9 mm }} }}]"),
        _ => String::new(),
    };
    write!(
        parts,
        "part stand {{\n  cad = {{ views = [{}]{sheet}{record} }}\n  base = base {{}}\n{body}}}\n",
        views[pick]
    )
    .unwrap();
    (parts, owed, level && pick == 0)
}

#[test]
fn every_fitted_seat_is_drawn_or_named_in_a_note() {
    let mut dice = Dice(0x5eed_1a7e);
    let (mut drawn, mut named, mut opened) = (0, 0, 0);
    for round in 0..40 {
        let (text, owed, level) = shafts(&mut dice);
        let record = Record::new([("stand.arcl".to_owned(), text.clone())].into());
        let made = record.draw("stand.arcl", None, Form::Svg);
        let made = made.unwrap_or_else(|wrong| panic!("{wrong:?}\n{text}"));
        for label in owed {
            let ringed = rounds(&made)
                .iter()
                .any(|round| round.label.contains(&label));
            let stands = ringed || dims(&made).iter().any(|dim| dim.label.contains(&label));
            let told = made.notes.iter().any(|note| note.0.contains(&label));
            assert!(
                stands != told,
                "{round} {label}: drawn {stands}, named {told}\n{:#?}\n{text}",
                made.notes
            );
            assert!(
                stands || !level,
                "{round} {label}: one more section holds it, yet it is only named"
            );
            drawn += u32::from(stands);
            named += u32::from(told);
        }
        opened += u32::from(level);
    }
    assert!(
        drawn > 5 && named > 5 && opened > 0,
        "{drawn} drawn, {named} named, {opened} opened"
    );
}

fn stand(base: (u32, u32, u32), cad: &str) -> Drawn {
    let (length, width, height) = base;
    let mut text = String::from(SEATED);
    write!(
        text,
        "part base {{\n  body = block {{ length = {length} mm, width = {width} mm, height = {height} mm }}\n}}\npart stand {{\n  cad = {{ views = [\"front\", \"left\"]{cad} }}\n  base = base {{}}\n"
    )
    .unwrap();
    for (index, (d, at)) in [(30, length / 4), (45, 2 * length / 3)]
        .into_iter()
        .enumerate()
    {
        write!(
            text,
            "  b{index} = bar {{ d = {d} mm }}\n  join b{index}.seat.start on base.body.top {{ at = {at} mm, across = 0 mm }}\n  r{index} = ring {{ d = {d} mm }}\n  join r{index}.body on b{index}.seat {{ at = 20 mm }}\n"
        )
        .unwrap();
    }
    text.push_str("}\n");
    let record = Record::new([("stand.arcl".to_owned(), text.clone())].into());
    let made = record.draw("stand.arcl", None, Form::Svg);
    made.unwrap_or_else(|wrong| panic!("{wrong:?}\n{text}"))
}

#[test]
fn a_section_draws_the_seats_only_where_room_is_left() {
    let titled = |made: &Drawn| {
        made.sheet
            .items
            .iter()
            .any(|item| matches!(item, Item::Words(words) if words.text == "A-A"))
    };
    let labels = ["\u{2300}30 k6", "\u{2300}45 k6"];
    let roomy = stand((900, 300, 40), "");
    for label in labels {
        assert!(
            dims(&roomy).iter().any(|dim| dim.label.contains(label)),
            "{label}"
        );
    }
    assert!(
        titled(&roomy) && said(&roomy).is_empty(),
        "{:?}",
        said(&roomy)
    );
    let tight = stand((300, 100, 500), ", sheet = \"A4\", scale = 0.25");
    assert!(!titled(&tight) && dims(&tight).iter().all(|dim| !dim.label.contains("k6")));
    let note = said(&tight)
        .into_iter()
        .find(|note| note.contains("no cut runs along"));
    let note = note.unwrap_or_default();
    assert!(
        labels.iter().all(|label| note.contains(label)) && note.contains("`section`"),
        "{note}"
    );
}

#[test]
fn a_section_for_uncut_seats_takes_a_smaller_scale_when_it_finds_no_room() {
    let cases = [
        (600, 200, 300, "A3"),
        (600, 200, 300, "A4"),
        (900, 400, 200, "A2"),
        (1000, 250, 250, "A3"),
    ];
    for (x, y, z, sheet) in cases {
        let mut text = String::from(SEATED);
        write!(
            text,
            "part base {{\n  body = block {{ length = {x} mm, width = {y} mm, height = {z} mm }}\n}}\npart stand {{\n  cad = {{ views = [\"front\", \"left\"], sheet = \"{sheet}\" }}\n  base = base {{}}\n"
        )
        .unwrap();
        for (index, d) in [32, 47, 58].into_iter().enumerate() {
            let at = x / 6 + x / 3 * u32::try_from(index).unwrap();
            write!(
                text,
                "  b{index} = bar {{ d = {d} mm }}\n  join b{index}.seat.start on base.body.front {{ at = {at} mm, across = 0 mm }}\n  r{index} = ring {{ d = {d} mm }}\n  join r{index}.body on b{index}.seat {{ at = 20 mm }}\n"
            )
            .unwrap();
        }
        text.push_str("}\n");
        let record = Record::new([("stand.arcl".to_owned(), text.clone())].into());
        let made = record.draw("stand.arcl", None, Form::Svg);
        let made = made.unwrap_or_else(|wrong| panic!("{wrong:?}\n{text}"));
        for label in ["\u{2300}32 k6", "\u{2300}47 k6", "\u{2300}58 k6"] {
            assert!(
                dims(&made).iter().any(|dim| dim.label.contains(label)),
                "{x} {y} {z} {sheet} {label}: {:?}",
                said(&made)
            );
        }
        assert!(
            said(&made)
                .iter()
                .all(|note| !note.contains("no cut runs along"))
        );
    }
}

#[test]
fn a_dims_record_on_a_seat_moves_its_fit_size_and_keeps_its_fit() {
    let fit = |made: &Drawn| {
        let found = dims(made)
            .into_iter()
            .filter(|dim| dim.label == "\u{2300}30 k6");
        found.cloned().collect::<Vec<Dim>>()
    };
    let usual = stand((900, 300, 40), "");
    let moved = stand(
        (900, 300, 40),
        ", dims = [{ diameter = \"b0.seat\", shift = { along = 12 mm } }]",
    );
    let (before, after) = (fit(&usual), fit(&moved));
    let labels: Vec<&str> = dims(&moved).iter().map(|dim| dim.label.as_str()).collect();
    assert!(before.len() == 1 && after.len() == 1, "{labels:?}");
    assert_ne!(before[0], after[0]);
    assert!(!labels.contains(&"\u{2300}30"), "{labels:?}");
    assert!(said(&moved).is_empty(), "{:?}", said(&moved));
}

#[test]
fn a_seat_is_drawn_or_named_when_a_record_asks_for_its_size() {
    for record in ["r0.bore", "b0.seat", "r1.bore"] {
        let made = stand(
            (900, 300, 40),
            &format!(", dims = [{{ diameter = \"{record}\" }}]"),
        );
        for label in ["\u{2300}30 k6", "\u{2300}45 k6"] {
            let stands = dims(&made).iter().any(|dim| dim.label == label);
            let told = made.notes.iter().any(|note| note.0.contains(label));
            assert!(
                stands != told,
                "{record} {label}: drawn {stands}, named {told}"
            );
        }
    }
}

#[test]
fn an_unprojectable_keyway_fit_does_not_block_an_assembly_sheet() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parts");
    let record = Record::read(&folder).unwrap();
    let made = record.draw("gearbox.arcl", None, Form::Svg).unwrap();
    let key_owed: Vec<_> = made
        .sheet
        .owed
        .iter()
        .filter(|gap| gap.what.contains("N9") || gap.what.contains("JS9"))
        .collect();
    assert!(key_owed.is_empty(), "{key_owed:?}");
    assert!(
        made.notes
            .iter()
            .all(|note| !note.0.contains("no cut runs along")),
        "{:?}",
        made.notes
    );
    let drawn: Vec<_> = dims(&made)
        .into_iter()
        .map(|dim| dim.label.clone())
        .collect();
    for expected in ["10 N9/h9", "14 N9/h9", "14 JS9/h9"] {
        assert!(
            drawn.contains(&expected.to_owned()),
            "{expected}: {drawn:?}"
        );
    }
}

#[test]
fn a_diameter_mark_on_a_keyway_slot_suggests_length_or_notes() {
    let text = "arc 0.1.0\n\nuse std/key\n\npart shaft {\n  body = cylinder { d = 30 mm, length = 80 mm }\n  slot = keyway { d = 30 mm, length = 40 mm }\n  join slot in body.side { at = 20 mm }\n  cad = { views = [\"left\"], dims = [{ diameter = \"slot.pocket\" }] }\n}\n";
    let record = Record::new([("shaft.arcl".to_owned(), text.to_owned())].into());
    let made = record.draw("shaft.arcl", None, Form::Svg).unwrap();
    let hit = made
        .notes
        .iter()
        .find(|note| note.0.contains("is not round here"));
    let msg = hit.map(|note| note.0.as_str()).unwrap_or("");
    assert!(
        msg.contains("`length`") && msg.contains("`cad.notes`"),
        "{:?}",
        made.notes
    );
}

#[test]
fn orthogonal_shaft_axes_show_both_fits_when_section_turns_to_section_top() {
    let text = r#"arc 0.1.0

part case {
  body = block { length = 240 mm, width = 160 mm, height = 180 mm }
  bore_a = cylinder { d = fit(50 mm, "H7"), length = 170 mm, cut = true }
  bore_b = cylinder { d = fit(50 mm, "H7"), length = 170 mm, cut = true }
  bore_x = cylinder { d = fit(44 mm, "H7"), length = 250 mm, cut = true }
  join bore_a in body.front { left = 70 mm, bottom = 50 mm }
  join bore_b in body.front { left = 170 mm, bottom = 50 mm }
  join bore_x in body.left { centred = true, bottom = 135 mm }
}

part shaft {
  in d = 30 mm
  in long = 200 mm
  body = cylinder { d = d, length = long }
}

part ring {
  in out = 50 mm
  in bore = 30 mm
  in long = 20 mm
  body = tube { d = out, bore = bore, length = long }
}

part line {
  in out = 50 mm
  in d = 30 mm
  in long = 200 mm
  bar = shaft { d = d, long = long }
  near = ring { out = out, bore = d }
  far = ring { out = out, bore = d }
  join near on bar.body { at = 25 mm }
  join far on bar.body { at = 135 mm }
}

part asm {
  case = case {}
  mid = line {}
  slow = line {}
  cross = line { out = 44 mm, d = 24 mm, long = 270 mm }
  join mid.bar on case.bore_a { at = 0 mm }
  join slow.bar on case.bore_b { at = 0 mm }
  join cross.bar on case.bore_x { at = 0 mm }
  cad = { views = ["section", "front", "left"], sheet = "A1", scale = 0.5 }
}
"#;
    let record = Record::new([("asm.arcl".to_owned(), text.to_owned())].into());
    let made = record.draw("asm.arcl", None, Form::Svg).unwrap();
    let labels: Vec<&str> = dims(&made).iter().map(|dim| dim.label.as_str()).collect();
    assert!(
        labels.iter().any(|l| l.contains("\u{2300}50 H7")),
        "missing Y-axis fit in {labels:?}; notes={:?}",
        made.notes
    );
    assert!(
        labels.iter().any(|l| l.contains("\u{2300}44 H7")),
        "missing X-axis fit in {labels:?}; notes={:?}",
        made.notes
    );
}

#[test]
fn a_window_shows_the_fit_of_every_seat_inside_its_outline() {
    let text = format!(
        "{SEATED}part base {{\n  body = block {{ length = 900 mm, width = 300 mm, height = 40 mm }}\n}}\npart stand {{\n  cad = {{ views = [\"front\", \"section_top\", \"left\"], open = [{{ of = \"b0\", view = \"front\", outline = [[-45 mm, -36 mm], [440 mm, -36 mm], [440 mm, 36 mm], [-45 mm, 36 mm]] }}] }}\n  base = base {{}}\n  b0 = bar {{ d = 30 mm }}\n  join b0.seat.start on base.body.top {{ at = 200 mm, across = 60 mm }}\n  r0 = ring {{ d = 30 mm }}\n  join r0.body on b0.seat {{ at = 20 mm }}\n  b1 = bar {{ d = 45 mm }}\n  join b1.seat.start on base.body.top {{ at = 580 mm, across = 60 mm }}\n  r1 = ring {{ d = 45 mm }}\n  join r1.body on b1.seat {{ at = 20 mm }}\n}}\n"
    );
    let record = Record::new([("stand.arcl".to_owned(), text)].into());
    let made = record.draw("stand.arcl", None, Form::Svg).unwrap();
    for label in ["\u{2300}30 k6", "\u{2300}45 k6"] {
        assert!(
            dims(&made).iter().any(|dim| dim.label.contains(label)),
            "{label}: {:?}",
            said(&made)
        );
    }
}
