use crate::layout::check::clash::Page;
use crate::ink::flat::{Box2, P2};
use crate::ink::paper::Item;
use crate::layout::marks::ask::Asked;
use crate::layout::marks::form::Form;
use crate::layout::marks::pick;
use crate::layout::marks::pick::{Choice, Input, Pick};
use crate::layout::marks::place::Frame;
use crate::layout::marks::say::Written;
use crate::layout::marks::style::Style;

use crate::layout::marks::spread::{Desk, Sketch};

impl Sketch {
    pub(crate) fn new(
        (form, asked): (Form, Asked),
        solid: &dyn Fn(P2) -> bool,
        (faced, auto): (bool, bool),
        inputs: &[Input],
    ) -> Option<Self> {
        if !faced && asked.picks.is_empty() {
            return None;
        }
        let choice = if !faced && !auto {
            Choice {
                picks: asked.picks,
                ..Choice::default()
            }
        } else {
            pick::choose(&form, solid, (asked, auto), inputs)
        };
        Some(Self { form, choice })
    }

    pub(crate) fn gives(&self, value: f64) -> bool {
        let picks = self.choice.picks.iter();
        picks
            .into_iter()
            .any(|pick| pick.hold.asked && (pick.value - value).abs() < 1e-3)
    }

    pub(crate) fn name(&mut self, at: P2, r: f64, label: &str) -> bool {
        let label = label.split_once("x ").map_or(label, |(_, rest)| rest);
        let form = &self.form;
        let own = |pick: &&mut Pick| {
            let rounds = pick.rounds.iter();
            let mut rounds = rounds.filter_map(|index| form.rounds.get(*index));
            rounds.any(|round| round.at.to(at) < 0.02 && (round.r - r).abs() < 0.02)
        };
        let found = self.choice.picks.iter_mut().find(own);
        found.is_some_and(|pick| {
            let count = crate::layout::marks::measure::times(pick.count);
            pick.label = Some(format!("{count}{label}"));
            true
        })
    }

    pub(crate) fn drop(&mut self, at: P2) {
        let form = &self.form;
        self.choice.picks.retain(|pick| {
            let rounds = pick.rounds.iter();
            let mut rounds = rounds.filter_map(|index| form.rounds.get(*index));
            !rounds.any(|round| round.full() && round.at.to(at) < round.r + 0.02)
        });
    }

    pub(crate) fn spread(
        &self,
        frame: &Frame,
        style: Style,
        written: &Written,
        others: &[Item],
    ) -> Vec<Item> {
        let Some(area) = self.form.area else {
            return Vec::new();
        };
        let mut desk = Desk {
            frame: Frame {
                camera: frame.camera,
                scale: 1.0,
                turn: 0.0,
            },
            scale: frame.scale,
            area,
            form: &self.form,
            written,
            style,
            page: Page::default(),
            lanes: Default::default(),
            items: Vec::new(),
            bases: Vec::new(),
            rays: Vec::new(),
        };
        desk.area = Box2 {
            low: desk.go(area.low),
            high: desk.go(area.high),
        };
        for item in others {
            desk.page.add(item);
        }
        desk.page.guard_sections(others);
        let mut picks: Vec<&Pick> = self.choice.picks.iter().collect();
        picks.sort_by(|a, b| {
            let free = |pick: &Pick| pick.hold.row.is_none();
            free(a).cmp(&free(b)).then(a.value.total_cmp(&b.value))
        });
        let mut rows = Vec::new();
        for pick in &picks {
            rows.extend(desk.length(pick).map(|row| (*pick, row)));
        }
        for (pick, row) in rows {
            desk.mend(pick, row, others);
        }
        for pick in &picks {
            desk.slant(pick);
            desk.angle(pick);
        }
        for pick in &picks {
            desk.ring(pick);
            desk.lead(pick);
        }
        desk.items
    }
}
