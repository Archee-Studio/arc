use super::{apart, close};
use crate::flat::{Box2, P2};
use crate::norm::Number;
use crate::sheet::ring::index::Index;
use crate::sheet::ring::{Field, Form, Stand, Tip, Wish, seat, sides, total};

#[test]
fn moving_two_tips_at_once_frees_crowded_leaders() {
    let field = Field {
        area: Box2 {
            low: P2::new(0.0, 0.0),
            high: P2::new(360.0, 270.0),
        },
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: false,
        form: Form::new(Stand::Shelf, Number::USUAL),
        shut: [false; 4],
    };
    let index = Index::new(field.rules, field.outlines, field.texts);
    let wishes: Vec<Wish> = (0..30_u32)
        .map(|idx| {
            let spin = f64::from(idx) * 2.399_963;
            let r = 2.0 * f64::from(idx).sqrt();
            let at = P2::new(r.mul_add(spin.cos(), 180.0), r.mul_add(spin.sin(), 135.0));
            let spots = [
                (0.0, 0.0),
                (6.0, 2.0),
                (-6.0, -2.0),
                (2.0, -6.0),
                (-2.0, 6.0),
            ];
            let tips = spots.map(|(x, y)| Tip {
                at: at.shift(2.0 * x, 2.0 * y),
                beside: Vec::new(),
            });
            Wish {
                numbers: vec![usize::try_from(idx).unwrap() + 1],
                tips: tips.to_vec(),
            }
        })
        .collect();
    let mut picks = sides(&wishes, &field, &index);
    let mut memo = super::super::cache::Memo::default();
    seat(&mut picks, &field, &index, &mut memo);
    let before = (close(&picks).len(), total(&picks, &field));
    let picks = apart(picks, &field, &index);
    let after = (close(&picks).len(), total(&picks, &field));
    assert!(
        after.0 < before.0 && after.1 < before.1,
        "{before:?} {after:?}"
    );
}
