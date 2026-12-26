use super::{READY, Tongue};

fn local() -> Tongue {
    Tongue {
        name: "vi",
        words: READY.get("vi"),
    }
}

#[test]
fn a_known_head_is_told_and_its_size_stays() {
    let words = READY.get("vi").unwrap();
    let (bolt, open) = (words["bolt"], words["open"]);
    let say = |text: &str| local().say(text);
    assert_eq!(say("Bolt M16 x 160"), format!("{bolt} M16 x 160"));
    assert_eq!(say("Bolt 160, open"), format!("{bolt} 160, {open}"));
    assert_eq!(say("Bolt of my own"), "Bolt of my own");
    assert_eq!(say("ISO 2768-mK"), "ISO 2768-mK");
}

#[test]
fn only_words_without_the_accents_of_the_language_are_named() {
    let texts = ["Hop so", "C45", words_of("bolt"), words_of("key")];
    let said = local().check(texts.map(str::to_owned).into_iter()).unwrap();
    assert!(said.contains("`Hop so`; write"), "{said}");
    let plain = Tongue {
        name: "en",
        words: None,
    };
    assert_eq!(plain.check(std::iter::once("Hop so".to_owned())), None);
}

fn words_of(name: &str) -> &'static str {
    READY.get("vi").unwrap()[name]
}
