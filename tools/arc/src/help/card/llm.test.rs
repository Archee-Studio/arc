use arc_syntax::units;

#[test]
fn llm_card_is_live_and_fits_token_budget() {
    let text = super::render();
    assert!(text.len() < 8000, "llm card too large: {} B", text.len());
    assert!(
        text.contains(&arc_syntax::CURRENT_EDITION.to_string()),
        "{text}"
    );
    assert!(text.contains("edition 0.2"), "{text}");
    assert!(text.contains("export seal"), "{text}");
    assert!(text.contains("arc fix"), "{text}");
    assert!(text.contains("arc read std --card --examples"), "{text}");
    assert!(text.contains("arc search --idiom"), "{text}");
    assert!(text.contains("arc doc --test"), "{text}");
    for (unit_name, _) in units() {
        assert!(
            text.contains(unit_name),
            "llm card missing live unit `{unit_name}`"
        );
    }
    for module in ["bearing", "gear", "bolt", "hole", "key"] {
        assert!(
            text.contains(module),
            "llm card missing std module `{module}`"
        );
    }
}
