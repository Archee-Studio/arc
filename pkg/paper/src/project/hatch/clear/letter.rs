pub(crate) use crate::layout::check::clash::is_section_mark;
use crate::project::hatch::clear::Label;
pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::paper::{Item, Words};

const OUT: [f64; 5] = [0.0, 1.0, 2.0, 3.0, 4.0];
const SIDE: [f64; 3] = [0.0, 4.0, -4.0];

fn seats(words: &Words, tip: P2, from: P2) -> Label {
    let way = tip.way(from);
    let seat = |out: f64, side: f64| {
        let at = words.at.along(way, out).along(way.left(), side);
        let far = 2.0f64.mul_add(out, 1.5 * side.abs());
        (
            far,
            vec![Item::Words(Words {
                at,
                ..words.clone()
            })],
        )
    };
    let each = SIDE.iter().flat_map(|side| OUT.map(|out| seat(out, *side)));
    Label::new(each.collect())
}

pub(crate) fn free(items: Vec<Item>) -> (Vec<Item>, Vec<Label>) {
    let (mut kept, mut letters) = (Vec::with_capacity(items.len()), Vec::new());
    for item in items {
        match (kept.last(), &item) {
            (Some(Item::Arrow { tip, from }), Item::Words(words)) if is_section_mark(words) => {
                letters.push(seats(words, *tip, *from));
            }
            _ => kept.push(item),
        }
    }
    (kept, letters)
}
