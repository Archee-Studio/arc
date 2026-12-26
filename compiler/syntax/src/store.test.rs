use super::{intern, plain, read, whole, write};
use crate::{Basis, Origin, Span};

#[test]
fn whole_mode_is_on_only_while_writing() {
    assert!(!whole());
    assert!(plain(&0));
    let origin = Origin {
        basis: Basis::Measured,
        reason: "tachometer".to_owned(),
        span: Span { start: 3, end: 9 },
    };
    let bytes = write(&origin).unwrap_or_default();
    assert!(!whole());
    let back: Result<Origin, _> = read(&bytes);
    assert_eq!(back.ok(), Some(origin));
}

#[test]
fn interned_names_are_shared() {
    let a = intern("shaft".to_owned());
    let b = intern("shaft".to_owned());
    assert!(std::ptr::eq(a, b));
}
