use super::{document, locator};

#[test]
fn noisy_sources_normalize_to_clean_citations() {
    assert_eq!(
        document(
            "ISO 6336-2, contact, with the pitch point zone factor, and life factors of through-hardened steel from ISO 6336-2 and 6336-3, kept to 1.6 at most"
        ),
        "ISO 6336-2"
    );
    assert_eq!(document("ISO 6336-6, of gears"), "ISO 6336-6");
    assert_eq!(document("ISO 281, load powers of bearings"), "ISO 281");
    assert_eq!(document("ISO 355 sizes"), "ISO 355");
    assert_eq!(
        document("EN 10025-2 for S grades as rolled, hardness near tensile / 3.4"),
        "EN 10025-2"
    );
    assert_eq!(document("EN 10025-2, S grades"), "EN 10025-2");
    assert_eq!(
        document("Shigley's Mechanical Engineering Design, DE-Goodman"),
        "Shigley's Mechanical Engineering Design"
    );
    assert_eq!(
        document("Shigley's Mechanical Engineering Design, DE-Goodman with Marin factors"),
        "Shigley's Mechanical Engineering Design"
    );
    assert_eq!(
        document("Shigley's Mechanical Engineering Design, gear force analysis"),
        "Shigley's Mechanical Engineering Design"
    );
    assert_eq!(
        document(
            "Trinh Chat, Le Van Uyen, Design of Mechanical Drives, vol. 1, equations 7.8 and 7.16, of worm wheels"
        ),
        "Trinh Chat, Le Van Uyen, Design of Mechanical Drives"
    );
    assert_eq!(locator("of gears"), "");
    assert_eq!(locator("load powers of bearings"), "");
    assert_eq!(
        locator("vol. 1, equations 7.8 and 7.16, of worm wheels"),
        "vol. 1, equations 7.8 and 7.16"
    );
    assert_eq!(locator("table 7-2, for those limits"), "table 7-2");
    assert_eq!(locator("table 7-1 for the notches"), "table 7-1");
    assert_eq!(
        locator("vol. 1, equation 6.43, tables 6.2 and 6.18"),
        "vol. 1, equation 6.43, tables 6.2 and 6.18"
    );
    assert_eq!(
        locator("vol. 2, tables 18-11 and 18-12, page 100 (160 and 186 there are misprints)"),
        "vol. 2, tables 18-11 and 18-12, page 100"
    );
}

#[test]
fn vietnamese_speech_localizes_table_leaks_and_textbook_titles() {
    let vi = super::super::speech::Speech { foreign: true };
    assert_eq!(vi.say("Element"), "Chi tiết");
    assert!(
        vi.say("share of the outside diameter where a jaw or gear coupling pushes; a smaller one is the safe side")
            .contains("tỉ lệ đường kính ngoài")
    );
    assert_eq!(
        vi.say("Trinh Chat, Le Van Uyen, Design of Mechanical Drives"),
        "Trịnh Chất, Lê Văn Uyển, Tính toán thiết kế hệ dẫn động cơ khí"
    );
    assert_eq!(
        vi.say("Nguyen Huu Loc, Fundamentals of Machine Design"),
        "Nguyễn Hữu Lộc, Cơ sở thiết kế máy"
    );
}
