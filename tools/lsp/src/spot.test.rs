use super::{Frame, Here};

fn here(text: &str) -> Here {
    Here::new(text, text.len())
}

#[test]
fn the_cursor_knows_what_is_open_around_it() {
    let found = here("arc 0.1.0\npart p {\n  cad = { marks = [{ face = \"bo");
    assert_eq!(found.part(), Some("p"));
    assert_eq!(found.quoted.as_deref(), Some("bo"));
    assert_eq!(found.frames.len(), 4);
    let found = here("part p {\n  b = cylinder { d = 5 mm, le");
    assert!(found.line.is_empty());
    assert!(
        matches!(found.frames.last(), Some(Frame::Record { of: Some(of), .. }) if of == "cylinder")
    );
    let found = here("part p {\n  join b on a.si");
    assert_eq!(found.chain(), Some(vec!["a".to_owned()]));
    assert!(here("part p {\n  d = 20 m").counted);
}

#[test]
fn unit_span_does_not_swallow_digits_on_dms_angles() {
    let text = "part p {\n  a = 45°";
    let found = here(text);
    assert!(found.counted);
    assert_eq!(&text[found.typed.start..found.typed.end], "°");

    let single = "part p {\n  a = 5°";
    let found = here(single);
    assert!(found.counted);
    assert_eq!(&single[found.typed.start..found.typed.end], "°");

    let metric = "part p {\n  d = 20 mm";
    let found = here(metric);
    assert!(found.counted);
    assert_eq!(&metric[found.typed.start..found.typed.end], "mm");
}
