use crate::ink::flat::{Box2, Ink, P2};
use crate::ink::paper::{Item, Sheet, TABLE, TITLE};
use crate::layout::check::clash::{Page, Plate, Rule};
use crate::layout::check::layout::frame_boxes;

const INSET: f64 = 0.5;
const SHOWN: usize = 3;

struct Block {
    name: &'static str,
    area: Box2,
}

fn reach(items: &[Item]) -> Option<Box2> {
    let page = Page::of(items);
    let ends = page.rules.iter().flat_map(|rule| [rule.a, rule.b]);
    let words = page.plates.iter().map(Plate::bounds);
    Box2::around(ends.chain(words.flat_map(|area| [area.low, area.high])))
}

fn blocks(sheet: &Sheet) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    for item in &sheet.frame {
        let (name, items) = match item {
            Item::Sign(sign) if sign.name == TABLE => ("a table", sign.placed()),
            Item::Sign(sign) if sign.name == TITLE => ("the title block", sign.placed()),
            Item::Words(_) => ("a note", vec![item.clone()]),
            _ => continue,
        };
        if let Some(area) = reach(&items) {
            out.push(Block { name, area });
        }
    }
    out
}

fn inside(rule: &Rule, area: &Box2) -> Option<P2> {
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for (from, to, least, most) in [
        (rule.a.x, rule.b.x, area.low.x + INSET, area.high.x - INSET),
        (rule.a.y, rule.b.y, area.low.y + INSET, area.high.y - INSET),
    ] {
        let by = to - from;
        if by.abs() < 1e-9 {
            if from <= least || from >= most {
                return None;
            }
            continue;
        }
        let (s, t) = ((least - from) / by, (most - from) / by);
        low = low.max(s.min(t));
        high = high.min(s.max(t));
    }
    (low < high).then(|| rule.a.mix(rule.b, f64::midpoint(low, high)))
}

fn drawn(rule: &&Rule) -> bool {
    matches!(rule.ink, Ink::Outline | Ink::Hidden | Ink::Thin)
}

fn beyond(sheet: &Sheet, page: &Page) -> Option<String> {
    let (outer, _) = frame_boxes(sheet);
    let lines = page.rules.iter().filter(drawn);
    let whole = Box2::around(lines.flat_map(|rule| [rule.a, rule.b]))?;
    let past = [
        outer.low.x - whole.low.x,
        outer.low.y - whole.low.y,
        whole.high.x - outer.high.x,
        whole.high.y - outer.high.y,
    ];
    let most = past.into_iter().fold(0.0, f64::max);
    (most > INSET).then(|| {
        format!(
            "the drawing is larger than the {}: it runs {most:.0} mm past the frame",
            sheet.name
        )
    })
}

fn covered(sheet: &Sheet, page: &Page, out: &mut Vec<String>) {
    for block in blocks(sheet) {
        let mut lines = page.rules.iter().filter(drawn);
        if let Some(at) = lines.find_map(|rule| inside(rule, &block.area)) {
            out.push(format!(
                "{} covers a view near {:.0}, {:.0} mm on the sheet",
                block.name, at.x, at.y
            ));
        }
    }
}

fn struck(sheet: &Sheet, page: &Page, out: &mut Vec<String>) {
    let leads = sheet.items.iter().flat_map(|item| match item {
        Item::Lead(lead) => vec![lead.clone()],
        Item::Sign(sign) => sign.leads.clone(),
        _ => Vec::new(),
    });
    for lead in leads {
        let runs = lead.points.windows(2).filter_map(|pair| match *pair {
            [a, b] => Some(Rule {
                a,
                b,
                ink: Ink::Dim,
            }),
            _ => None,
        });
        for rule in runs {
            for plate in &page.plates {
                if plate.label().chars().any(char::is_alphanumeric)
                    && plate.span(&rule, INSET).is_some()
                {
                    let at = plate.center();
                    out.push(format!(
                        "a leader runs through the text \"{}\" near {:.0}, {:.0} mm on the sheet",
                        plate.label(),
                        at.x,
                        at.y
                    ));
                }
            }
        }
    }
}

pub(crate) fn verdict(sheet: &Sheet) -> Vec<String> {
    let page = Page::of(&sheet.items);
    let mut out: Vec<String> = beyond(sheet, &page).into_iter().collect();
    covered(sheet, &page, &mut out);
    let mut struck_by = Vec::new();
    struck(sheet, &page, &mut struck_by);
    struck_by.sort_unstable();
    struck_by.dedup();
    let more = struck_by.len().saturating_sub(SHOWN);
    out.extend(struck_by.into_iter().take(SHOWN));
    if more > 0 {
        out.push(format!("{more} more leaders run through a text"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::verdict;
    use crate::ink::flat::{Ink, P2, Path2, Stroke};
    use crate::ink::paper::{Anchor, Item, Lead, Sheet, Sign, TABLE, Words};

    fn line(ink: Ink, a: (f64, f64), b: (f64, f64)) -> Item {
        Item::Stroke(Stroke {
            ink,
            path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
        })
    }

    fn table() -> Item {
        let corners = [(0.0, 0.0), (80.0, 0.0), (80.0, 40.0), (0.0, 40.0)];
        let sides = corners.iter().zip(corners.iter().cycle().skip(1));
        Item::Sign(Box::new(Sign {
            name: TABLE,
            at: P2::new(300.0, 50.0),
            turn: 0.0,
            parts: sides.map(|(a, b)| line(Ink::Frame, *a, *b)).collect(),
            tags: Vec::new(),
            leads: Vec::new(),
            code: None,
            grid: None,
            layer: None,
        }))
    }

    fn sheet(items: Vec<Item>) -> Sheet {
        let mut sheet = Sheet::blank(1.0);
        sheet.frame.push(table());
        for (a, b) in [
            ((10.0, 10.0), (410.0, 10.0)),
            ((410.0, 10.0), (410.0, 287.0)),
            ((410.0, 287.0), (10.0, 287.0)),
            ((10.0, 287.0), (10.0, 10.0)),
        ] {
            sheet.frame.push(line(Ink::Frame, a, b));
        }
        sheet.items = items;
        sheet
    }

    fn says(items: Vec<Item>, word: &str) -> bool {
        let found = verdict(&sheet(items));
        found.len() == 1 && found.iter().all(|say| say.contains(word))
    }

    #[test]
    fn a_view_beside_the_table_is_a_good_sheet() {
        let view = vec![line(Ink::Outline, (20.0, 20.0), (299.0, 280.0))];
        assert_eq!(verdict(&sheet(view)), Vec::<String>::new());
    }

    #[test]
    fn a_view_under_the_table_is_a_bad_sheet() {
        let view = vec![line(Ink::Outline, (20.0, 70.0), (400.0, 70.0))];
        assert!(says(view, "a table covers a view"));
    }

    #[test]
    fn a_view_past_the_frame_is_a_bad_sheet() {
        let view = vec![line(Ink::Outline, (20.0, 200.0), (460.0, 200.0))];
        assert!(says(view, "50 mm past the frame"));
    }

    #[test]
    fn a_leader_through_a_text_is_a_bad_sheet() {
        let words = Item::Words(Words {
            at: P2::new(100.0, 100.0),
            text: "SHAFT".to_owned(),
            height: 3.5,
            turn: 0.0,
            anchor: Anchor::Left,
            ink: Ink::Text,
        });
        let lead = |y: f64| {
            Item::Lead(Lead {
                points: vec![P2::new(80.0, y), P2::new(180.0, y)],
                dot: false,
                arrow: 2.5,
            })
        };
        assert!(says(vec![words.clone(), lead(101.5)], "runs through the text"));
        assert!(verdict(&sheet(vec![words, lead(98.0)])).is_empty());
    }
}
