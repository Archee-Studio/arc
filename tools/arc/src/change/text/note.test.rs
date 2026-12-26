use std::collections::BTreeMap;

use super::swapped;

#[test]
fn only_numbers_that_name_a_part_change() {
    let new: BTreeMap<usize, usize> = [(3, 5), (4, 3), (5, 4)].into_iter().collect();
    let say = |text: &str| swapped(text, &new).unwrap_or_else(|| text.to_owned());
    for (text, now) in [
        ("Grind part 3 after fitting.", "Grind part 5 after fitting."),
        (
            "Items 3, 4 and 5 are greased",
            "Items 5, 3 and 4 are greased",
        ),
        ("Pos. 4: see sheet 4", "Pos. 3: see sheet 4"),
        ("Part no. 5, 3 mm thick", "Part no. 4, 3 mm thick"),
        ("Sheet 3 of 5", "Sheet 3 of 5"),
        ("part 3 of 5", "part 3 of 5"),
        ("3 holes, 5 mm deep", "3 holes, 5 mm deep"),
        ("part 3.5 mm off", "part 3.5 mm off"),
        ("part 30", "part 30"),
    ] {
        assert_eq!(say(text), now);
    }
}
