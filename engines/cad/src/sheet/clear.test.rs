use std::cell::RefCell;

use super::{Desk, Label, cost};
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Dim, Item, Lead, Sign, Words};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, most: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        f64::from(u32::try_from(self.0 % 1000).unwrap()) / 1000.0 * most
    }

    fn spot(&mut self) -> P2 {
        P2::new(self.roll(60.0), self.roll(40.0))
    }

    fn line(&mut self) -> Item {
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(self.spot(), self.spot()),
        })
    }

    fn words(&mut self, text: &str) -> (f64, Vec<Item>) {
        let words = Words {
            at: self.spot(),
            text: text.to_owned(),
            height: 3.5,
            turn: 0.0,
            anchor: Anchor::Left,
            ink: Ink::Dim,
        };
        (self.roll(20.0), vec![Item::Words(words)])
    }

    fn dim(&mut self) -> Item {
        let (a, b) = (self.spot(), self.spot());
        Item::Dim(Dim {
            a,
            b: P2::new(b.x, a.y),
            line: P2::new(a.x, self.roll(40.0)),
            turn: 0.0,
            label: "100".to_owned(),
            value: 100.0,
            bare: false,
            slide: 0.0,
            spot: None,
            layer: None,
        })
    }

    fn sign(&mut self) -> Item {
        let lead = Lead {
            points: vec![self.spot(), self.spot()],
            dot: true,
            arrow: 0.0,
        };
        Item::Sign(Box::new(Sign {
            name: "ITEM",
            at: P2::default(),
            turn: 0.0,
            parts: Vec::new(),
            tags: Vec::new(),
            leads: vec![lead],
            code: None,
            grid: None,
            layer: None,
        }))
    }
}

#[test]
fn placing_ends_with_the_best_state_seen_and_loses_no_label() {
    let mut dice = Dice(0x5eed_1a7e);
    for round in 0..300 {
        let mut items: Vec<Item> = (0..3).map(|_| dice.line()).collect();
        items.extend((0..4).map(|_| dice.dim()));
        let label = |text| Label::new((0..5).map(|_| dice.words(text)).collect());
        let labels = ["high", "low"].map(label).into();
        let desk = Desk { items, labels };
        let seen = RefCell::new(Vec::new());
        let dice = RefCell::new(&mut dice);
        let number = |drawn: &[Item]| {
            let signs: Vec<Item> = (0..3).map(|_| dice.borrow_mut().sign()).collect();
            seen.borrow_mut().push(cost(drawn, &signs));
            signs
        };
        let area = Box2 {
            low: P2::default(),
            high: P2::new(60.0, 40.0),
        };
        let out = desk.settle((area, 8.0), &number);
        let (signs, drawn): (Vec<Item>, Vec<Item>) = out
            .into_iter()
            .partition(|item| matches!(item, Item::Sign(_)));
        let seen = seen.into_inner();
        let least = seen.iter().copied().fold(f64::MAX, f64::min);
        assert!(cost(&drawn, &signs) <= least, "{round}: {seen:?}");
        let passes = seen.iter().fold(0.0, |sum, _| sum + 1.0);
        assert!(passes <= seen[0] + 2.0, "{round}: {seen:?}");
        let count = |wanted: &str| {
            let found = drawn.iter().filter(|item| match item {
                Item::Words(words) => words.text == wanted,
                Item::Dim(dim) => dim.label == wanted,
                _ => false,
            });
            found.count()
        };
        assert_eq!(["high", "low", "100"].map(count), [1, 1, 4], "{round}");
    }
}
