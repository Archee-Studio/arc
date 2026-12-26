use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use arc_design::{Ask, Design, Lever, Library, PartMemo, Quantity, Spot, Value, attempt_with_memo};
use arc_rules::{CompiledRules, Verdict};
use arc_solid::Body;
use arc_syntax::{Basis, unit};
use serde::Serialize;

use crate::body::clash::look;
use crate::engine;
use crate::verify::{judged, misses};

const STEPS: [f64; 11] = [0.01, 0.03, 0.1, 0.2, 0.35, 0.5, 0.75, 0.9, 2.0, 4.0, 9.0];
const TURNS: usize = 50;
const PUSHES: usize = 4;
const CLOSE: f64 = 1e-7;
const DIGITS: i32 = 5;
pub(crate) const REACH: f64 = 10.0;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Move {
    pub(crate) path: String,
    pub(crate) from: Value,
    pub(crate) to: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) basis: Option<Basis>,
    pub(crate) file: String,
    pub(crate) line: usize,
    #[serde(skip)]
    pub(crate) base: f64,
    #[serde(skip)]
    pub(crate) spot: Spot,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Remedy {
    pub(crate) moves: Vec<Move>,
    pub(crate) breaks: Vec<String>,
    pub(crate) still_failing: usize,
    pub(crate) shape_checked: bool,
    #[serde(skip)]
    pub(crate) broken: Vec<usize>,
    #[serde(skip)]
    pub(crate) change: f64,
}

impl Remedy {
    pub(crate) fn same(&self, other: &Self) -> bool {
        let holds = |one: &Move| {
            let mut moves = other.moves.iter();
            moves.any(|two| (one.spot, one.base.to_bits()) == (two.spot, two.base.to_bits()))
        };
        self.moves.len() == other.moves.len() && self.moves.iter().all(holds)
    }

    pub(crate) const fn clean(&self) -> bool {
        self.breaks.is_empty()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Mark {
    key: String,
    pub(crate) text: String,
    pub(crate) pass: bool,
    margin: Option<f64>,
}

pub(crate) fn marks(design: &Design, verdicts: &[Verdict]) -> Vec<Mark> {
    let checks = design.checks.iter().enumerate().map(|(index, check)| Mark {
        key: format!("{index}"),
        text: check.test.clone(),
        pass: check.pass,
        margin: check.tried.as_ref().and_then(|tried| tried.margin),
    });
    let mut seen: HashMap<String, usize> = HashMap::new();
    let tests = verdicts.iter().map(|verdict| {
        let on = verdict.on.join(" and ");
        let key = format!("{} {} {} {on}", verdict.file, verdict.line, verdict.rule);
        let count = seen.entry(key.clone()).or_default();
        *count += 1;
        Mark {
            key: format!("{key} {count}"),
            text: format!("{} on {on}", verdict.rule),
            pass: verdict.pass,
            margin: verdict.margin,
        }
    });
    checks.chain(tests).collect()
}

type Swaps = Vec<(Spot, f64)>;
type Marks = Rc<Vec<Mark>>;
type Memo = HashMap<Vec<(Spot, u64)>, Option<Marks>>;

pub(crate) struct Search<'l> {
    pub(crate) library: &'l Library,
    pub(crate) part: Option<&'l str>,
    pub(crate) rules: &'l [CompiledRules],
    pub(crate) base: Vec<Mark>,
    pub(crate) faults: Vec<String>,
    pub(crate) end: Cell<Instant>,
    pub(crate) tried: Cell<usize>,
    pub(crate) stopped: Cell<bool>,
    memo: RefCell<Memo>,
    parts: RefCell<PartMemo>,
}

pub(crate) fn faults(design: &Design, bodies: &[Body]) -> Vec<String> {
    let seen = look(design, bodies);
    let clashes = seen.clashes.iter();
    let clashes = clashes.map(|clash| format!("{} and {} would share space", clash.a, clash.b));
    let missed = misses(bodies).into_iter();
    let missed = missed.map(|path| format!("{path} would remove nothing"));
    let crossed = seen.crossed.iter();
    let crossed = crossed.map(|fault| format!("{} would no longer fit", fault.at));
    let broken = engine::limits(&engine::run(design)).into_iter();
    clashes.chain(missed).chain(crossed).chain(broken).collect()
}

fn whole(size: f64) -> i32 {
    (-12..=12)
        .find(|power| f64::from(*power) >= size)
        .unwrap_or(12)
}

struct Axis<'d> {
    lever: &'d Lever,
    number: &'d Quantity,
    factor: f64,
    whole: bool,
    sign: f64,
}

impl Axis<'_> {
    fn scale(&self) -> f64 {
        if self.number.base == 0.0 {
            self.factor
        } else {
            self.number.base.abs()
        }
    }

    fn stops(&self, from: f64) -> Vec<f64> {
        let start = self.number.base;
        let away = self.sign * if start < 0.0 { -1.0 } else { 1.0 };
        let mut out: Vec<f64> = Vec::new();
        for step in STEPS {
            if away < 0.0 && step >= 1.0 && start != 0.0 {
                break;
            }
            let mut stop = (self.sign * self.scale()).mul_add(step, start);
            if self.whole {
                stop = if self.sign > 0.0 {
                    stop.ceil()
                } else {
                    stop.floor()
                };
            }
            if self.sign * (stop - from) > 0.0 && out.last() != Some(&stop) {
                out.push(stop);
            }
        }
        out
    }

    fn aim(
        &self,
        (first, before): (f64, f64),
        (second, after): (f64, f64),
        past: f64,
    ) -> Option<f64> {
        if after <= before || after >= 0.0 {
            return None;
        }
        let reach = (second - first) * -after / (after - before);
        let aim = past.mul_add(reach, second);
        let aim = match (self.whole, self.sign > 0.0) {
            (true, true) => aim.ceil(),
            (true, false) => aim.floor(),
            _ => aim,
        };
        let last = self.stops(second).last().copied()?;
        (self.sign * (last - aim) > 0.0).then_some(aim)
    }

    fn value(&self, base: f64) -> Value {
        Value::Number(Quantity {
            base,
            ..self.number.clone()
        })
    }

    fn neat(&self, found: f64) -> Vec<f64> {
        let size = found / self.factor;
        let room = (0.02 * (found - self.number.base).abs()).max(0.002 * found.abs()) / self.factor;
        let top = if size == 0.0 {
            0
        } else {
            whole(size.abs().log10().ceil())
        };
        let mut out: Vec<f64> = Vec::new();
        for power in (top - DIGITS..=top).rev() {
            let step = 10_f64.powi(power);
            if self.whole && power < 0 {
                break;
            }
            let count = size / step;
            let beyond = if self.sign > 0.0 {
                count.ceil()
            } else {
                count.floor()
            };
            for count in [count.round(), beyond] {
                let near = if power < 0 {
                    count / 10_f64.powi(-power)
                } else {
                    count * step
                };
                let base = near * self.factor;
                if (near - size).abs() <= room && !out.contains(&base) {
                    out.push(base);
                }
            }
        }
        out
    }
}

impl<'l> Search<'l> {
    pub(crate) fn new(
        (library, part, rules): (&'l Library, Option<&'l str>, &'l [CompiledRules]),
        (base, faults): (Vec<Mark>, Vec<String>),
        end: Instant,
    ) -> Self {
        Self {
            library,
            part,
            rules,
            base,
            faults,
            end: Cell::new(end),
            tried: Cell::new(0),
            stopped: Cell::new(false),
            memo: RefCell::default(),
            parts: RefCell::new(PartMemo::new()),
        }
    }

    fn late(&self) -> bool {
        if Instant::now() >= self.end.get() {
            self.stopped.set(true);
        }
        self.stopped.get()
    }

    fn build(&self, ask: &Ask) -> Option<(Design, Vec<Body>)> {
        self.tried.set(self.tried.get() + 1);
        attempt_with_memo(self.library, self.part, ask, &mut self.parts.borrow_mut()).ok()
    }

    fn at(&self, swaps: &Swaps) -> Option<Marks> {
        let key: Vec<(Spot, u64)> = swaps.iter().map(|(s, v)| (*s, v.to_bits())).collect();
        if let Some(known) = self.memo.borrow().get(&key) {
            return known.clone();
        }
        if self.late() {
            return None;
        }
        let ask = Ask {
            swaps: swaps.clone(),
            light: self.rules.is_empty(),
            ..crate::engine::ask()
        };
        let found = self.build(&ask).and_then(|(design, bodies)| {
            let judged = judged(&design, &bodies, self.rules).ok()?;
            Some(Rc::new(marks(&design, &judged.verdicts)))
        });
        self.memo.borrow_mut().insert(key, found.clone());
        found
    }

    fn mark<'m>(&self, marks: &'m Marks, index: usize) -> Option<&'m Mark> {
        let key = &self.base.get(index)?.key;
        marks.iter().find(|mark| mark.key == *key)
    }

    fn holds(&self, marks: &Marks, wanted: &[usize]) -> bool {
        let pass = |index: &usize| self.mark(marks, *index).is_some_and(|mark| mark.pass);
        wanted.iter().all(pass)
    }

    fn broken(&self, marks: &Marks) -> Vec<usize> {
        let held = self.base.iter().enumerate().filter(|(_, mark)| mark.pass);
        held.map(|(index, _)| index)
            .filter(|index| !self.holds(marks, &[*index]))
            .collect()
    }

    fn margin(&self, marks: Option<&Marks>, wanted: &[usize]) -> Option<f64> {
        let marks = marks?;
        wanted
            .iter()
            .map(|index| self.mark(marks, *index)?.margin)
            .try_fold(f64::INFINITY, |least, margin| Some(least.min(margin?)))
    }

    fn with(swaps: &Swaps, axis: &Axis<'_>, base: f64) -> Swaps {
        let mut swaps = swaps.clone();
        swaps.push((axis.lever.spot, base));
        swaps
    }

    fn seek(&self, swaps: &Swaps, axis: &Axis<'_>, from: f64, wanted: &[usize]) -> Option<f64> {
        let at = |base: f64| self.at(&Self::with(swaps, axis, base));
        let good = |marks: &Marks| self.holds(marks, wanted);
        let mut low = from;
        let mut high = None;
        let mut known = self.margin(self.at(swaps).as_ref(), wanted);
        for stop in axis.stops(from) {
            if axis.sign * (stop - low) <= 0.0 {
                continue;
            }
            let found = at(stop);
            if self.stopped.get() {
                return None;
            }
            if found.as_ref().is_some_and(good) {
                high = Some(stop);
                break;
            }
            let now = self.margin(found.as_ref(), wanted);
            let aims = known.zip(now).map(|(known, now)| {
                [1.001, 1.0].map(|past| axis.aim((low, known), (stop, now), past))
            });
            (low, known) = (stop, now);
            for aim in aims.into_iter().flatten().flatten() {
                let found = at(aim);
                if self.stopped.get() {
                    return None;
                }
                if found.as_ref().is_some_and(good) {
                    high = Some(aim);
                    break;
                }
            }
            if high.is_some() {
                break;
            }
        }
        let mut high = high?;
        for turn in 0..TURNS {
            if (high - low).abs() <= CLOSE * high.abs().max(axis.scale() * CLOSE)
                || (axis.whole && (high - low).abs() <= 1.0)
            {
                break;
            }
            let middle = f64::midpoint(low, high);
            let (under, over) = (at(low), at(high));
            let open = |index: &usize| {
                let under = under.as_ref();
                under.is_none_or(|under| !self.holds(under, &[*index]))
            };
            let open: Vec<usize> = wanted.iter().copied().filter(open).collect();
            let under = self.margin(under.as_ref(), &open);
            let over = self.margin(over.as_ref(), &open);
            if over.is_some_and(|over| over.abs() < 1e-12 * axis.scale()) {
                break;
            }
            let guess = match (under, over) {
                (Some(under), Some(over)) if turn % 3 < 2 && under < 0.0 && over > 0.0 => {
                    (high - low).mul_add(under / (under - over), low)
                }
                _ => middle,
            };
            let guess = if axis.whole { guess.round() } else { guess };
            let guess = if [low, high].contains(&guess) {
                if axis.whole { middle.round() } else { middle }
            } else {
                guess
            };
            if at(guess).as_ref().is_some_and(good) {
                high = guess;
            } else {
                low = guess;
            }
            if self.stopped.get() {
                break;
            }
        }
        Some(high)
    }

    fn axes<'d>(lever: &'d Lever) -> Vec<Axis<'d>> {
        let Some(number) = lever.value.number() else {
            return Vec::new();
        };
        let factor = unit(&number.shown().1).map_or(1.0, |unit| unit.factor);
        let whole = number.dims == [0; 5] && number.base.fract() == 0.0;
        [1.0, -1.0]
            .map(|sign| Axis {
                lever,
                number,
                factor,
                whole,
                sign,
            })
            .into()
    }

    fn along(
        &self,
        swaps: &Swaps,
        axis: &Axis<'_>,
        (target, all): (&[usize], bool),
    ) -> Option<(f64, Vec<usize>)> {
        let held = self.base.iter().enumerate().filter(|(_, mark)| mark.pass);
        let mut wanted = target.to_vec();
        if all {
            wanted.extend(held.map(|(index, _)| index));
        }
        let mut from = axis.number.base;
        let mut first: Option<(f64, Vec<usize>)> = None;
        for _ in 0..PUSHES {
            let Some(found) = self.seek(swaps, axis, from, &wanted) else {
                break;
            };
            let broken = self.broken(&self.at(&Self::with(swaps, axis, found))?);
            let neat = axis.neat(found).into_iter().find_map(|base| {
                let marks = self.at(&Self::with(swaps, axis, base))?;
                let now = self.broken(&marks);
                let same = now.iter().all(|index| broken.contains(index));
                (self.holds(&marks, &wanted) && same).then_some((base, now))
            });
            let Some((base, broken)) = neat else { break };
            if broken.is_empty() {
                return Some((base, broken));
            }
            from = base;
            wanted.extend(broken.iter().copied());
            first = first.or(Some((base, broken)));
        }
        first
    }

    fn moved(axis: &Axis<'_>, base: f64) -> Move {
        let lever = axis.lever;
        Move {
            path: lever.paths.first().cloned().unwrap_or_default(),
            from: lever.value.clone(),
            to: axis.value(base),
            basis: lever.origin.as_ref().map(|origin| origin.basis),
            file: lever.file.clone(),
            line: lever.line,
            base,
            spot: lever.spot,
        }
    }

    pub(crate) fn way(&self, before: &[Move], lever: &Lever, target: &[usize]) -> Option<Remedy> {
        let swaps: Swaps = before.iter().map(|one| (one.spot, one.base)).collect();
        let mut best: Option<Remedy> = None;
        let mut axes = Self::axes(lever);
        let better = |axis: &Axis<'_>| {
            let stop = axis.stops(axis.number.base).first().copied();
            let marks = stop.and_then(|stop| self.at(&Self::with(&swaps, axis, stop)));
            self.margin(marks.as_ref(), target)
        };
        if let [one, two] = axes.as_slice()
            && better(two) > better(one)
        {
            axes.reverse();
        }
        for axis in axes {
            if best.as_ref().is_some_and(Remedy::clean) {
                break;
            }
            let goal = (target, !before.is_empty());
            let Some((base, broken)) = self.along(&swaps, &axis, goal) else {
                continue;
            };
            let Some(marks) = self.at(&Self::with(&swaps, &axis, base)) else {
                continue;
            };
            let mut moves = before.to_vec();
            moves.push(Self::moved(&axis, base));
            let broken_failing = broken
                .iter()
                .filter(|&&index| self.mark(&marks, index).is_some_and(|mark| !mark.pass))
                .count();
            let way = Remedy {
                moves,
                breaks: self.texts(&broken),
                still_failing: marks
                    .iter()
                    .filter(|mark| !mark.pass)
                    .count()
                    .saturating_sub(broken_failing),
                shape_checked: false,
                change: (base - axis.number.base).abs() / axis.scale(),
                broken,
            };
            let better = best.as_ref().is_none_or(|known| {
                (way.broken.len().min(1), way.change) < (known.broken.len().min(1), known.change)
            });
            if better {
                best = Some(way);
            }
        }
        best
    }

    pub(crate) fn edge(&self, lever: &Lever, way: &Remedy) -> Option<Move> {
        let goal = way.moves.last()?.base;
        let start = lever.value.number()?.base;
        let back = |axis: &Axis<'_>| axis.sign * (start - goal) > 0.0;
        let axis = Self::axes(lever).into_iter().find(back)?;
        let held = |base: f64| {
            let marks = self.at(&Self::with(&Vec::new(), &axis, base))?;
            Some(self.broken(&marks).is_empty())
        };
        let (mut good, mut bad) = (start, goal);
        for _ in 0..TURNS {
            if (good - bad).abs() <= CLOSE * axis.scale()
                || (axis.whole && (good - bad).abs() <= 1.0)
            {
                break;
            }
            let middle = f64::midpoint(good, bad);
            let middle = if axis.whole { middle.round() } else { middle };
            if held(middle)? {
                good = middle;
            } else {
                bad = middle;
            }
        }
        let neat = axis.neat(good).into_iter();
        let base = neat
            .filter(|base| axis.sign * (start - base) > 0.0)
            .find(|base| held(*base) == Some(true))?;
        Some(Self::moved(&axis, base))
    }

    pub(crate) fn texts(&self, indices: &[usize]) -> Vec<String> {
        let marks = indices.iter().filter_map(|index| self.base.get(*index));
        let mut out: Vec<String> = Vec::new();
        for mark in marks {
            if !out.contains(&mark.text) {
                out.push(mark.text.clone());
            }
        }
        out
    }

    pub(crate) fn shape(&self, way: &mut Remedy) {
        if way.shape_checked || !way.clean() || self.late() {
            return;
        }
        let ask = Ask {
            swaps: way.moves.iter().map(|one| (one.spot, one.base)).collect(),
            ..crate::engine::ask()
        };
        way.shape_checked = true;
        way.breaks = match self.build(&ask) {
            Some((design, bodies)) => {
                let found = faults(&design, &bodies).into_iter();
                found.filter(|one| !self.faults.contains(one)).collect()
            }
            None => vec!["the shape can no longer be built".to_owned()],
        };
    }
}
