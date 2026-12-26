use super::has_num;

#[test]
fn has_num_rejects_empty_needle_and_respects_utf8_boundaries() {
    assert!(!has_num("", ""));
    assert!(!has_num("t = 5", ""));
    assert!(has_num("t = 5", "5"));
    assert!(has_num("độ dày φ5mm", "5"));
    assert!(has_num("épaisseur 5,0 — fini", "5,0"));
    assert!(!has_num("độ dày 15mm", "5"));
    assert!(!has_num("t = 5.5", "5"));
    assert!(!has_num("t = 5,5", "5"));
    assert!(has_num("t = 15, t = 5mm", "5"));
}
