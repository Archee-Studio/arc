use super::landing::{LEAN, rest};
use super::place::{Board, Call};
use crate::clash::{Page, Plate, Rule};
use crate::flat::{Box2, Ink, P2, Stroke};
use crate::paper::{ARROW, Anchor, Item, Lead, TEXT, Words, wide};
use crate::tally::Drawn;

impl Board<'_> {
    pub(super) fn labels(&mut self, strokes: &[Stroke]) {
        let mut notes = std::mem::take(&mut self.notes);
        let key = |note: &Call| {
            let first = note.0.first();
            first.map_or_else(P2::default, |(p, r)| p.polar(*r, LEAN))
        };
        notes.sort_by(|a, b| {
            let (a, b) = (key(a), key(b));
            a.x.total_cmp(&b.x).then(b.y.total_cmp(&a.y))
        });
        let mut kept: Vec<Call> = Vec::new();
        for note in notes {
            let over = |known: &Call| {
                let near = |(p, _): &(P2, f64)| known.0.iter().any(|(q, _)| p.to(*q) < 0.05);
                known.1 == note.1 && note.0.iter().all(near)
            };
            if !kept.iter().any(over) {
                kept.push(note);
            }
        }
        let first = self.placed(&kept, strokes);
        let best = if first.1 == 0 {
            first
        } else {
            kept.reverse();
            let second = self.placed(&kept, strokes);
            if second.1 < first.1 { second } else { first }
        };
        self.items.extend(best.0);
    }

    fn placed(&self, notes: &[Call], strokes: &[Stroke]) -> (Vec<Item>, usize) {
        let mut out: Vec<Item> = Vec::new();
        let mut struck = 0;
        let mut taken = self.obstacles(strokes);
        let lane = self.area.high.y + self.above.end(self.row);
        let mut x = f64::NEG_INFINITY;
        let mut plates: Vec<Plate> = self.items.iter().flat_map(plates).collect();
        let mut drawn: Vec<Drawn> = self.items.iter().filter_map(Drawn::read).collect();
        for (tips, label) in notes {
            let width = wide(label, TEXT);
            let room = |knee: P2, side: f64| {
                let (a, b) = (
                    knee.x.min(knee.x + side * width),
                    knee.x.max(knee.x + side * width),
                );
                Box2 {
                    low: P2::new(a - 1.5, knee.y - 1.5),
                    high: P2::new(b + 1.5, knee.y + TEXT + 2.0),
                }
            };
            let free = |tip: P2, (dx, dy): (f64, f64)| {
                let (knee, side) = (tip.shift(dx, dy), dx.signum());
                let space = room(knee, side);
                let free = !taken.iter().any(|p| space.holds(*p));
                free.then_some((tip, knee, side))
            };
            let spots = || {
                let (near, far) = OFFSETS.split_at(NEARBY);
                [near, far].into_iter().flat_map(|ring| {
                    tips.iter().flat_map(move |tip| {
                        ring.iter().flat_map(move |by| {
                            let found = rest(strokes, *tip, *by).into_iter();
                            found.filter_map(move |tip| free(tip, *by))
                        })
                    })
                })
            };
            let clear = |spot: &(P2, P2, f64)| {
                let rule = Rule {
                    a: spot.0,
                    b: spot.1,
                    ink: Ink::Dim,
                };
                !plates.iter().any(|plate| plate.span(&rule, 0.0).is_some())
            };
            let apart = |(tip, knee, side): &(P2, P2, f64)| {
                let own = Drawn::lead(&[*tip, *knee, knee.shift(side * width, 0.0)]);
                !drawn.iter().any(|other| own.crosses(other))
            };
            let top = tips
                .iter()
                .map(|(p, r)| p.polar(*r, LEAN))
                .reduce(|a, b| if b.y > a.y { b } else { a });
            let tip = top.unwrap_or_default();
            let row = || {
                (0..4_i32).flat_map(move |up| {
                    (0..12_i32).flat_map(move |by| {
                        [1.0, -1.0].map(|side: f64| {
                            let over = 5.0f64.mul_add(f64::from(by), 4.0);
                            let y = 7.0f64.mul_add(f64::from(up), lane);
                            (tip, P2::new(side.mul_add(over, tip.x), y), side)
                        })
                    })
                })
            };
            let empty = |spot: &(P2, P2, f64)| {
                let space = room(spot.1, spot.2);
                clear(spot) && !taken.iter().any(|p| space.holds(*p))
            };
            let found = spots()
                .find(|spot| clear(spot) && apart(spot))
                .or_else(|| row().find(|spot| empty(spot) && apart(spot)))
                .or_else(|| spots().find(clear))
                .or_else(|| spots().next())
                .or_else(|| row().find(empty));
            let (tip, knee, side) = found.unwrap_or_else(|| {
                let start = (tip.x + 4.0).max(x + 8.0);
                x = start + width;
                (tip, P2::new(start, lane), 1.0)
            });
            let end = knee.shift(side * width, 0.0);
            struck += usize::from(!apart(&(tip, knee, side)));
            let space = room(knee, side);
            for i in 0..=12 {
                for j in 0..=4 {
                    let (s, t) = (f64::from(i) / 12.0, f64::from(j) / 4.0);
                    taken.push(P2::new(
                        space.low.mix(space.high, s).x,
                        space.low.mix(space.high, t).y,
                    ));
                }
            }
            let lead = Item::Lead(Lead {
                points: vec![tip, knee, end],
                dot: false,
                arrow: ARROW,
            });
            drawn.extend(Drawn::read(&lead));
            out.push(lead);
            let words = Words {
                at: P2::new(knee.x.min(end.x), knee.y + 1.0),
                text: label.clone(),
                height: TEXT,
                turn: 0.0,
                anchor: Anchor::Left,
                ink: Ink::Dim,
            };
            plates.push(Plate::new(&words));
            out.push(Item::Words(words));
        }
        (out, struck)
    }
}

fn plates(item: &Item) -> Vec<Plate> {
    let mut page = Page::default();
    page.add(item);
    page.plates
}

const NEARBY: usize = 16;
const OFFSETS: [(f64, f64); 28] = [
    (5.0, 8.0),
    (-5.0, 8.0),
    (5.0, -11.0),
    (-5.0, -11.0),
    (9.0, 13.0),
    (-9.0, 13.0),
    (9.0, -16.0),
    (-9.0, -16.0),
    (15.0, 6.0),
    (-15.0, 6.0),
    (15.0, -9.0),
    (-15.0, -9.0),
    (13.0, 20.0),
    (-13.0, 20.0),
    (13.0, -23.0),
    (-13.0, -23.0),
    (22.0, 8.0),
    (-22.0, 8.0),
    (22.0, -11.0),
    (-22.0, -11.0),
    (20.0, 28.0),
    (-20.0, 28.0),
    (20.0, -31.0),
    (-20.0, -31.0),
    (32.0, 14.0),
    (-32.0, 14.0),
    (32.0, -17.0),
    (-32.0, -17.0),
];
