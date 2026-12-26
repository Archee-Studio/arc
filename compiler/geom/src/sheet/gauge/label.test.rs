use super::*;

#[test]
fn a_value_is_written_as_the_style_says() {
    let form = Form::default();
    assert_eq!(form.number(22.5), "22,5");
    assert_eq!(form.number(35.0), "35");
    assert_eq!(form.number(0.125), "0,13");
    assert_eq!(form.number(22.499_999_999_9), "22,5");
    let half = Form {
        digits: 0,
        step: 0.0,
        ..Form::default()
    };
    assert_eq!(half.number(2.5), "3");
    let short = Form {
        zeros: 4,
        comma: false,
        ..Form::default()
    };
    assert_eq!(short.number(0.5), ".50");
}

#[test]
fn only_the_measured_number_changes_in_a_text() {
    assert_eq!(renumber("35.0", 35.0, "42,5", 0).as_deref(), Some("42,5"));
    assert_eq!(
        renumber("%%c75k6", 75.0, "80", 0).as_deref(),
        Some("%%c80k6")
    );
    assert_eq!(
        renumber("\\A0;22 N9{\\H1.00x;\\S 0^ -0,052;}", 22.0, "24", 0).as_deref(),
        Some("\\A0;24 N9{\\H1.00x;\\S 0^ -0,052;}")
    );
    assert_eq!(renumber("2x45", 45.0, "50", 0).as_deref(), Some("2x50"));
    assert_eq!(renumber("4x4", 4.0, "5", 1).as_deref(), Some("4x5"));
    assert_eq!(renumber("7H7", 7.0, "8", 0).as_deref(), Some("8H7"));
    assert_eq!(renumber("abc", 45.0, "50", 0), None);
    assert_eq!(renumber("M20x1,5", 1.5, "2", 0).as_deref(), Some("M20x2"));
}

#[test]
fn a_typed_text_stays_and_a_cleared_one_shows_the_measure_again() {
    let form = Form {
        post: "%%c<>k6".to_owned(),
        ..Form::default()
    };
    let say = |label: &str, was: &str, text: &str, old: f64, new: f64| {
        relabel(label, (was, text), (old, new), (&form, &form))
    };
    assert_eq!(say("%%c75k6", "<>", "<>", 75.0, 80.0).unwrap(), "%%c80k6");
    assert_eq!(
        say("%%c75k6", "<>", "2x<>", 75.0, 75.0).unwrap(),
        "2x%%c75k6"
    );
    assert_eq!(say("ABC", "ABC", "ABC", 75.0, 80.0).unwrap(), "ABC");
    assert_eq!(say("ABC", "ABC", "", 75.0, 80.0).unwrap(), "%%c80k6");
    assert_eq!(say("\\A1;75", "", "Lap", 75.0, 75.0).unwrap(), "\\A1;Lap");
    let fit = Form {
        post: "%%c<> H7/k6".to_owned(),
        ..Form::default()
    };
    assert_eq!(
        relabel("%%c75k6", ("", ""), (75.0, 80.0), (&form, &fit)).unwrap(),
        "%%c80 H7/k6"
    );
    assert_eq!(relabel("75", ("", ""), (75.0, 80.0), (&form, &fit)), None);
    let odd = Form {
        plain: false,
        ..Form::default()
    };
    assert_eq!(relabel("ABC", ("ABC", ""), (7.0, 7.0), (&odd, &odd)), None);
}
