use super::crossings;
use crate::flat::{Box2, P2};
use crate::norm::Number;
use crate::sheet::ring::cache::FastMap;
use crate::sheet::ring::{Field, Form, Pick, Stand, Tip, Wish, crossed, ring, ring_in};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, most: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        f64::from(u32::try_from(self.0 % 10_000).unwrap()) / 10_000.0 * most
    }

    fn rule(&mut self) -> (P2, P2) {
        let at = P2::new(self.roll(200.0) - 40.0, self.roll(170.0) - 40.0);
        let long = 10.0 + self.roll(110.0);
        if self.roll(1.0) < 0.5 {
            (at, at.shift(long, 0.0))
        } else {
            (at, at.shift(0.0, long))
        }
    }
}

fn walk<'w>(options: &[Vec<Pick<'w>>], chosen: &mut Vec<Pick<'w>>, field: &Field<'_>) -> bool {
    let Some((first, rest)) = options.split_first() else {
        return true;
    };
    for pick in first {
        chosen.push(pick.clone());
        let apart = chosen
            .iter()
            .all(|other| std::ptr::eq(other.wish, pick.wish) || !other.space().meets(pick.space()));
        if apart && crossings(chosen, field) == 0 && walk(rest, chosen, field) {
            return true;
        }
        chosen.pop();
    }
    false
}

fn free_slots<'w>(wishes: &'w [Wish], field: &Field<'_>) -> Option<Vec<Pick<'w>>> {
    let mut options = Vec::new();
    for wish in wishes {
        let mut own = Vec::new();
        for tip in &wish.tips {
            for side in field.open() {
                own.push(Pick {
                    wish,
                    side,
                    tip: tip.at,
                    center: field.straight(side, tip.at),
                    form: field.form,
                });
            }
        }
        options.push(own);
    }
    let mut chosen: Vec<Pick<'w>> = Vec::new();
    walk(&options, &mut chosen, field).then_some(chosen)
}

#[test]
fn no_leader_crosses_a_size_or_a_leader_when_a_free_slot_exists() {
    let mut dice = Dice(0x0b41_100e);
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(120.0, 90.0),
    };
    let mut tested = 0;
    for round in 0..400 {
        let rules: Vec<(P2, P2)> = (0..1 + round % 6).map(|_| dice.rule()).collect();
        let wishes: Vec<Wish> = (0..1 + round % 3)
            .map(|number| Wish {
                numbers: vec![number + 1],
                tips: (0..2)
                    .map(|_| Tip {
                        at: P2::new(10.0 + dice.roll(100.0), 10.0 + dice.roll(70.0)),
                        beside: Vec::new(),
                    })
                    .collect(),
            })
            .collect();
        let field = Field {
            area,
            rules: &rules,
            outlines: &[],
            texts: &[],
            hatched: false,
            form,
            shut: [false; 4],
        };
        if free_slots(&wishes, &field).is_none() {
            continue;
        }
        tested += 1;
        let spots = ring(&wishes, &field);
        let leaders: Vec<(P2, P2)> = spots
            .iter()
            .map(|spot| (spot.tip, form.end(spot.center, spot.tip)))
            .collect();
        for (index, leader) in leaders.iter().enumerate() {
            let rule = rules.iter().find(|rule| crossed(*leader, **rule));
            assert!(
                rule.is_none(),
                "{round}: {leader:?} crosses {rule:?} in {spots:?}"
            );
            let other = leaders
                .iter()
                .skip(index + 1)
                .find(|other| crossed(*leader, **other));
            assert!(other.is_none(), "{round}: {leader:?} crosses {other:?}");
        }
    }
    assert!(tested > 150, "{tested}");
}

#[test]
fn free_never_returns_overlapping_stacks_or_hits_clear_obstacle() {
    use super::{free, obstacle_hits, overlaps};
    use crate::clash::Plate;
    use crate::paper::{Anchor, Words};
    use crate::sheet::ring::Side;
    use crate::sheet::ring::index::Index;

    let base = Form::new(Stand::Shelf, Number::USUAL);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(120.0, 90.0),
    };
    let obstacle = Plate::new(&Words {
        at: P2::new(146.0, 45.0),
        text: "GDT".to_owned(),
        height: 7.0,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: crate::flat::Ink::Dim,
    });
    let texts = [obstacle];
    let rules = [(P2::new(40.0, 10.0), P2::new(40.0, 80.0))];
    let field = Field {
        area,
        rules: &rules,
        outlines: &[],
        texts: &texts,
        hatched: false,
        form: base,
        shut: [false; 4],
    };
    let index = Index::new(&rules, &[], &texts);
    let wishes = [
        Wish {
            numbers: vec![15, 16, 17],
            tips: vec![Tip {
                at: P2::new(100.0, 75.0),
                beside: Vec::new(),
            }],
        },
        Wish {
            numbers: vec![52, 53],
            tips: vec![Tip {
                at: P2::new(100.0, 20.0),
                beside: Vec::new(),
            }],
        },
    ];
    let picks = vec![
        Pick {
            wish: &wishes[0],
            side: Side::Right,
            tip: wishes[0].tips[0].at,
            center: P2::new(146.0, 25.0),
            form: base.many(wishes[0].numbers.len()),
        },
        Pick {
            wish: &wishes[1],
            side: Side::Right,
            tip: wishes[1].tips[0].at,
            center: P2::new(146.0, 72.0),
            form: base.many(wishes[1].numbers.len()),
        },
    ];
    let initial_hits = obstacle_hits(&picks, &index);
    let out = free(picks, &field, &index, &FastMap::default());
    assert!(!overlaps(&out), "free returned overlapping stacks");
    assert!(obstacle_hits(&out, &index) <= initial_hits);
}

#[test]
fn untangle_never_creates_overlapping_balloon_stacks() {
    use super::overlaps;
    use crate::sheet::ring::{Side, untangle};

    let base = Form::new(Stand::Shelf, Number::USUAL);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(120.0, 100.0),
    };
    let wishes = [
        Wish {
            numbers: vec![15, 16, 17],
            tips: vec![Tip {
                at: P2::new(20.0, 80.0),
                beside: Vec::new(),
            }],
        },
        Wish {
            numbers: vec![52],
            tips: vec![Tip {
                at: P2::new(20.0, 20.0),
                beside: Vec::new(),
            }],
        },
        Wish {
            numbers: vec![25, 26],
            tips: vec![Tip {
                at: P2::new(25.0, 50.0),
                beside: Vec::new(),
            }],
        },
    ];
    let mut picks = vec![
        Pick {
            wish: &wishes[0],
            side: Side::Left,
            tip: wishes[0].tips[0].at,
            center: P2::new(-26.0, 10.0),
            form: base.many(wishes[0].numbers.len()),
        },
        Pick {
            wish: &wishes[1],
            side: Side::Left,
            tip: wishes[1].tips[0].at,
            center: P2::new(-26.0, 42.0),
            form: base.many(wishes[1].numbers.len()),
        },
        Pick {
            wish: &wishes[2],
            side: Side::Left,
            tip: wishes[2].tips[0].at,
            center: P2::new(-26.0, 80.0),
            form: base.many(wishes[2].numbers.len()),
        },
    ];
    let _ = untangle(&mut picks, area);
    assert!(!overlaps(&picks), "untangle returned overlapping stacks");
}

fn crossing_rounds(count: usize, stack: usize, inner: Option<Box2>) -> Vec<usize> {
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 140.0),
    };
    let mut dice = Dice(0x2545_f491_4f6c_dd1d);
    let mut crossing = Vec::new();
    for round in 0..80 {
        let rules: Vec<(P2, P2)> = (0..14).map(|_| dice.rule()).collect();
        let wishes: Vec<Wish> = (0..count)
            .map(|number| Wish {
                numbers: if number % 3 == 0 {
                    (1..=stack).map(|more| 2 * number + more).collect()
                } else {
                    vec![2 * number + 1]
                },
                tips: vec![Tip {
                    at: P2::new(10.0 + dice.roll(180.0), 10.0 + dice.roll(120.0)),
                    beside: Vec::new(),
                }],
            })
            .collect();
        let field = Field {
            area,
            rules: &rules,
            outlines: &[],
            texts: &[],
            hatched: false,
            form,
            shut: [false; 4],
        };
        let spots = match inner {
            Some(inner) => ring_in(&wishes, &field, inner),
            None => ring(&wishes, &field),
        };
        let leaders: Vec<(P2, P2)> = spots
            .iter()
            .map(|spot| {
                let own = form.many(spot.numbers.len());
                (spot.tip, own.end(spot.center, spot.tip))
            })
            .collect();
        let met = |(index, one): (usize, &(P2, P2))| {
            let mut rest = leaders.iter().skip(index + 1);
            rest.any(|two| crossed(*one, *two))
        };
        if leaders.iter().enumerate().any(met) {
            crossing.push(round);
        }
    }
    crossing
}

#[test]
fn leaders_of_a_crowded_view_never_cross_each_other() {
    let tight = Box2 {
        low: P2::new(-45.0, -45.0),
        high: P2::new(245.0, 185.0),
    };
    let mut found = Vec::new();
    for (count, stack, inner) in [
        (9, 1, None),
        (12, 2, None),
        (9, 1, Some(tight)),
        (12, 2, Some(tight)),
    ] {
        let rounds = crossing_rounds(count, stack, inner);
        if !rounds.is_empty() {
            found.push((count, stack, inner.is_some(), rounds));
        }
    }
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_number_inside_the_view_trades_places_with_one_on_the_rail() {
    use crate::sheet::ring::{Side, uncross};

    let form = Form::new(Stand::Shelf, Number::USUAL);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(120.0, 100.0),
    };
    let wishes = [
        (1, P2::new(80.0, 75.0)),
        (2, P2::new(90.0, 55.0)),
        (3, P2::new(20.0, 12.0)),
    ]
    .map(|(number, at)| Wish {
        numbers: vec![number],
        tips: vec![Tip {
            at,
            beside: Vec::new(),
        }],
    });
    let rail = -form.out(Side::Left);
    let seats = [
        P2::new(20.0, 50.0),
        P2::new(rail, 60.0),
        P2::new(rail, 15.0),
    ];
    let picks: Vec<Pick<'_>> = wishes
        .iter()
        .zip(seats)
        .map(|(wish, center)| Pick {
            wish,
            side: Side::Left,
            tip: wish.tips[0].at,
            center,
            form,
        })
        .collect();
    assert!(crossed(picks[0].leader(), picks[1].leader()));
    let out = uncross(picks, area);
    for (index, one) in out.iter().enumerate() {
        let mut rest = out.iter().skip(index + 1);
        assert!(!rest.any(|two| crossed(one.leader(), two.leader())));
        let mut all = out.iter().enumerate();
        assert!(!all.any(|(other, two)| other != index && two.holds(one.leader())));
    }
    assert!((out[0].center.x - rail).abs() < 1e-9);
    assert!((out[1].center.x - 20.0).abs() < 1e-9);
}
