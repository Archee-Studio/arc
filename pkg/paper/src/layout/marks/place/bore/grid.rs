use crate::ink::flat::{Box2, Ink, P2};
use crate::layout::check::clash::Rule;
use crate::layout::check::clash::map::BoxGrid;
use crate::project::hatch::clear::knockout::Knockout;
use crate::project::part::ring::{HatchRegion, crossed};

pub(super) struct BoreGrid {
    rules: BoxGrid,
    outlines: BoxGrid,
    outline_indices: Vec<usize>,
    thin: BoxGrid,
    thin_indices: Vec<usize>,
    hatches: BoxGrid,
}

impl BoreGrid {
    pub(super) fn build(rules: &[Rule], cut: &[HatchRegion]) -> Self {
        let mut outline_indices = Vec::new();
        let mut outline_boxes = Vec::new();
        let mut thin_indices = Vec::new();
        let mut thin_boxes = Vec::new();
        let mut rule_boxes = Vec::with_capacity(rules.len());
        for (idx, rule) in rules.iter().enumerate() {
            let b = Box2::segment(rule.a, rule.b);
            rule_boxes.push(b);
            if rule.ink == Ink::Outline {
                outline_indices.push(idx);
                outline_boxes.push(b);
            } else if rule.ink == Ink::Thin {
                thin_indices.push(idx);
                thin_boxes.push(b);
            }
        }
        Self {
            rules: BoxGrid::build(rule_boxes),
            outlines: BoxGrid::build(outline_boxes),
            outline_indices,
            thin: BoxGrid::build(thin_boxes),
            thin_indices,
            hatches: BoxGrid::build(cut.iter().map(|h| h.bounds).collect()),
        }
    }

    pub(super) fn rules_in<'a>(&self, rules: &'a [Rule], area: Box2, mut f: impl FnMut(&'a Rule) -> bool) {
        self.rules.query(area, |idx| {
            rules.get(idx).is_some_and(&mut f)
        });
    }

    pub(super) fn outlines_in<'a>(&self, rules: &'a [Rule], area: Box2, mut f: impl FnMut(&'a Rule) -> bool) -> bool {
        self.outlines.query(area, |pos| {
            self.outline_indices
                .get(pos)
                .and_then(|&idx| rules.get(idx))
                .is_some_and(&mut f)
        })
    }

    pub(super) fn thin_in<'a>(&self, rules: &'a [Rule], area: Box2, mut f: impl FnMut(&'a Rule) -> bool) {
        self.thin.query(area, |pos| {
            self.thin_indices
                .get(pos)
                .and_then(|&idx| rules.get(idx))
                .is_some_and(&mut f)
        });
    }

    pub(super) fn hatches_in<'a>(&self, cut: &'a [HatchRegion], area: Box2, mut f: impl FnMut(&'a HatchRegion) -> bool) -> bool {
        self.hatches.query(area, |idx| {
            cut.get(idx).is_some_and(&mut f)
        })
    }

    pub(super) fn point_in_cut(&self, cut: &[HatchRegion], p: P2) -> bool {
        self.hatches_in(cut, Box2 { low: p, high: p }, |part| part.contains(p))
    }

    pub(super) fn cut_crossed_len(&self, cut: &[HatchRegion], a: P2, b: P2) -> f64 {
        let mut sum = 0.0;
        self.hatches_in(cut, Box2::segment(a, b), |part| {
            sum += part.crossed_len(a, b);
            false
        });
        sum
    }

    pub(super) fn cut_first_at<'a>(&self, cut: &'a [HatchRegion], p: P2) -> Option<&'a HatchRegion> {
        let mut best: Option<(usize, &'a HatchRegion)> = None;
        self.hatches.query(Box2 { low: p, high: p }, |idx| {
            if best.is_some_and(|(b, _)| idx >= b) {
                return false;
            }
            if let Some(part) = cut.get(idx)
                && part.contains(p)
            {
                best = Some((idx, part));
            }
            false
        });
        best.map(|(_, part)| part)
    }

    pub(super) fn loose_tips(&self, rules: &[Rule], tips: [P2; 2], touch: f64) -> f64 {
        tips.iter()
            .filter(|tip| {
                let area = Box2 {
                    low: tip.shift(-touch, -touch),
                    high: tip.shift(touch, touch),
                };
                !self.outlines_in(rules, area, |rule| rule.gap(**tip) < touch)
            })
            .fold(0.0, |sum, _| sum + 20.0)
    }

    pub(super) fn wall_gap(&self, rules: &[Rule], (a, b): (P2, P2), across: P2, line: f64, along: f64) -> f64 {
        let mut gap = f64::INFINITY;
        let deep = across.left();
        let (low, high) = (a.dot(across), b.dot(across));
        self.outlines_in(rules, Box2::segment(a, b).padded(along), |rule| {
            let (s, t) = (rule.a.dot(across), rule.b.dot(across));
            if (rule.a.dot(deep) - rule.b.dot(deep)).abs() < 0.2
                && s.max(t).min(high) - s.min(t).max(low) > 1.0
            {
                let g = (rule.a.dot(deep).midpoint(rule.b.dot(deep)) - line).abs();
                gap = gap.min(g);
            }
            false
        });
        gap
    }

    pub(super) fn struck_cost(
        &self,
        rules: &[Rule],
        (a, b): (P2, P2),
        (words, across, near): (P2, P2, f64),
        field: &Knockout,
        (thin, lying): (f64, f64),
    ) -> f64 {
        let mut struck = 0.0_f64;
        let nbox = Box2 {
            low: words.shift(-near, -near),
            high: words.shift(near, near),
        };
        let deep = across.left();
        self.rules_in(rules, nbox, |rule| {
            if rule.gap(words) < near && field.clip_line(rule.a, rule.b).is_some() {
                let level = (rule.b.dot(deep) - rule.a.dot(deep)).abs() < 0.1;
                struck += if rule.ink == Ink::Thin {
                    thin
                } else if level {
                    lying
                } else {
                    0.3
                };
            }
            false
        });
        self.thin_in(rules, Box2::segment(a, b), |rule| {
            if crossed((rule.a, rule.b), (a, b)) {
                struck += thin;
            }
            false
        });
        struck.min(40.0)
    }
}
