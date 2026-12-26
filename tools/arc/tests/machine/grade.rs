use arc::Record;

fn number(body: &str, name: &str) -> f64 {
    let record = Record {
        files: [(
            "grade.arcl".into(),
            format!(
                "arc 0.1.0\nuse std/tooth\nuse std/drive\nuse std/bevel\npart sample {{\n  {body}\n}}\n"
            ),
        )]
        .into(),
        ..Record::default()
    };
    let design = record.design("grade.arcl", None).unwrap();
    design
        .root
        .fact(name)
        .and_then(arc::Value::number)
        .unwrap()
        .base
}

fn grade(tooth: &str, velocity: f64) -> f64 {
    number(
        &format!(
            "item = gear_grade {{ velocity = {velocity} mps, tooth = \"{tooth}\" }}\n  found = item.grade"
        ),
        "found",
    )
}

#[test]
fn the_grade_steps_at_the_edges_of_the_table() {
    for (tooth, velocity, wanted) in [
        ("spur", 0.0, 9.0),
        ("spur", 2.0, 9.0),
        ("spur", 2.01, 8.0),
        ("spur", 6.0, 8.0),
        ("spur", 6.01, 7.0),
        ("spur", 10.0, 7.0),
        ("spur", 10.01, 6.0),
        ("spur", 15.0, 6.0),
        ("spur", 40.0, 6.0),
        ("helical", 4.0, 9.0),
        ("helical", 4.01, 8.0),
        ("helical", 10.0, 8.0),
        ("helical", 10.01, 7.0),
        ("helical", 15.01, 6.0),
        ("helical", 30.0, 6.0),
        ("bevel", 1.5, 9.0),
        ("bevel", 1.51, 8.0),
        ("bevel", 4.01, 7.0),
        ("bevel", 8.01, 6.0),
        ("spiral", 3.0, 9.0),
        ("spiral", 7.01, 7.0),
    ] {
        assert_eq!(grade(tooth, velocity), wanted, "{tooth} at {velocity} m/s");
    }
}

#[test]
fn a_running_direction_does_not_change_the_grade() {
    assert_eq!(grade("spur", -6.01), 7.0);
}

#[test]
fn spur_and_helical_sums_grade_from_their_speed() {
    let sum = |extra: &str| {
        number(
            &format!(
                "item = gear_strength {{ torque = 50 Nm, module = 3 mm, teeth = 20, mate_teeth = 80, width = 50 mm, hardness = 230{extra} }}\n  found = item.grade"
            ),
            "found",
        )
    };
    assert_eq!(sum(""), 0.0);
    assert_eq!(sum(", speed = 600 rpm"), 9.0);
    assert_eq!(sum(", speed = 700 rpm"), 8.0);
    assert_eq!(sum(", speed = 700 rpm, helix = 10 deg"), 9.0);
    assert_eq!(sum(", speed = 700 rpm, grade = 7"), 7.0);
}

#[test]
fn bevel_sums_grade_from_their_speed() {
    let cone = "item = bevel_strength { torque = 95 Nm, speed = 720 rpm, module = 4 mm, teeth = 23, mate_teeth = 69 }";
    let velocity = number(
        &format!("{cone}\n  found = item.velocity / (1 mps)"),
        "found",
    );
    let grade_of = number(&format!("{cone}\n  found = item.grade"), "found");
    assert_eq!(grade_of, grade("bevel", velocity));
    let own = number(
        "item = bevel_strength { torque = 95 Nm, speed = 720 rpm, module = 4 mm, teeth = 23, mate_teeth = 69, grade = 6 }\n  found = item.grade",
        "found",
    );
    assert_eq!(own, 6.0);
}
