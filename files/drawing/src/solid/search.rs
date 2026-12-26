#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Lit(usize);

impl Lit {
    const fn yes(var: usize) -> Self {
        Self(2 * var + 1)
    }

    const fn var(self) -> usize {
        self.0 / 2
    }

    const fn held(self) -> bool {
        self.0 % 2 == 1
    }

    pub(super) const fn not(self) -> Self {
        Self(self.0 ^ 1)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Mark {
    value: Option<bool>,
    depth: usize,
    why: Option<usize>,
    heat: f64,
    last: bool,
    seen: bool,
}

#[derive(Debug, Default)]
pub(super) struct Solver {
    marks: Vec<Mark>,
    rules: Vec<Vec<Lit>>,
    watch: Vec<Vec<usize>>,
    trail: Vec<Lit>,
    turns: Vec<usize>,
    head: usize,
    step: f64,
    broken: bool,
    tries: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Found {
    Yes,
    No,
    Unsure,
}

impl Solver {
    pub(super) fn new() -> Self {
        Self {
            step: 1.0,
            ..Self::default()
        }
    }

    pub(super) fn var(&mut self) -> Lit {
        self.marks.push(Mark::default());
        self.watch.extend([Vec::new(), Vec::new()]);
        Lit::yes(self.marks.len() - 1)
    }

    pub(super) fn leaning(&mut self) -> Lit {
        let lit = self.var();
        if let Some(mark) = self.marks.last_mut() {
            mark.last = true;
        }
        lit
    }

    pub(super) fn value(&self, lit: Lit) -> Option<bool> {
        let mark = self.marks.get(lit.var())?;
        mark.value.map(|value| value == lit.held())
    }

    fn set(&mut self, lit: Lit, why: Option<usize>) {
        let depth = self.turns.len();
        if let Some(mark) = self.marks.get_mut(lit.var()) {
            mark.value = Some(lit.held());
            mark.last = lit.held();
            mark.depth = depth;
            mark.why = why;
        }
        self.trail.push(lit);
    }

    fn listen(&mut self, lit: Lit, rule: usize) {
        if let Some(row) = self.watch.get_mut(lit.0) {
            row.push(rule);
        }
    }

    pub(super) fn rule(&mut self, lits: &[Lit]) {
        self.back(0);
        let mut own: Vec<Lit> = lits.to_vec();
        own.sort_unstable();
        own.dedup();
        let mirrored = own
            .iter()
            .zip(own.iter().skip(1))
            .any(|(a, b)| a.var() == b.var());
        if mirrored || own.iter().any(|lit| self.value(*lit) == Some(true)) {
            return;
        }
        own.retain(|lit| self.value(*lit).is_none());
        match own.as_slice() {
            [] => self.broken = true,
            [one] => self.set(*one, None),
            _ => {
                self.add(own);
            }
        }
    }

    fn add(&mut self, own: Vec<Lit>) -> usize {
        let index = self.rules.len();
        for lit in own.iter().take(2) {
            self.listen(*lit, index);
        }
        self.rules.push(own);
        index
    }

    fn back(&mut self, depth: usize) {
        while self.turns.len() > depth {
            let start = self.turns.pop().unwrap_or(0);
            for lit in self.trail.split_off(start) {
                if let Some(mark) = self.marks.get_mut(lit.var()) {
                    mark.value = None;
                    mark.why = None;
                }
            }
        }
        self.head = self.head.min(self.trail.len());
    }

    fn spread(&mut self) -> Option<usize> {
        while let Some(lit) = self.trail.get(self.head).copied() {
            self.head += 1;
            let gone = lit.not();
            let row = self.watch.get_mut(gone.0).map(std::mem::take);
            let row = row.unwrap_or_default();
            let mut kept = Vec::with_capacity(row.len());
            let mut clash = None;
            for (at, index) in row.iter().copied().enumerate() {
                let marks = &self.marks;
                let value = |lit: Lit| {
                    let mark = marks.get(lit.var())?;
                    mark.value.map(|value| value == lit.held())
                };
                let Some(own) = self.rules.get_mut(index) else {
                    continue;
                };
                if own.first() == Some(&gone) {
                    own.swap(0, 1);
                }
                let first = own.first().copied().unwrap_or(gone);
                if value(first) == Some(true) {
                    kept.push(index);
                    continue;
                }
                let free = own
                    .iter()
                    .enumerate()
                    .skip(2)
                    .find(|(_, lit)| value(**lit) != Some(false))
                    .map(|(slot, lit)| (slot, *lit));
                if let Some((slot, next)) = free {
                    own.swap(1, slot);
                    self.listen(next, index);
                    continue;
                }
                kept.push(index);
                if value(first) == Some(false) {
                    clash = Some(index);
                    kept.extend(row.iter().copied().skip(at + 1));
                    break;
                }
                self.set(first, Some(index));
            }
            if let Some(slot) = self.watch.get_mut(gone.0) {
                slot.extend(kept);
            }
            if clash.is_some() {
                return clash;
            }
        }
        None
    }

    fn warm(&mut self, var: usize) {
        let step = self.step;
        if let Some(mark) = self.marks.get_mut(var) {
            mark.heat += step;
        }
        if step > 1e80 {
            for mark in &mut self.marks {
                mark.heat *= 1e-80;
            }
            self.step *= 1e-80;
        }
    }

    fn learn(&mut self, clash: usize) -> (Vec<Lit>, usize) {
        let depth = self.turns.len();
        let mut out = Vec::new();
        let mut open = 0;
        let mut rule = Some(clash);
        let mut at = self.trail.len();
        let mut pivot: Option<Lit> = None;
        loop {
            let own = rule.and_then(|index| self.rules.get(index)).cloned();
            for lit in own.unwrap_or_default() {
                if Some(lit) == pivot {
                    continue;
                }
                let var = lit.var();
                let Some(mark) = self.marks.get_mut(var) else {
                    continue;
                };
                if mark.seen || mark.depth == 0 {
                    continue;
                }
                mark.seen = true;
                if mark.depth == depth {
                    open += 1;
                } else {
                    out.push(lit);
                }
                self.warm(var);
            }
            while at > 0 {
                at -= 1;
                let lit = self.trail.get(at).copied();
                let seen = lit.and_then(|lit| self.marks.get(lit.var()));
                if seen.is_some_and(|mark| mark.seen) {
                    pivot = lit;
                    break;
                }
            }
            let Some(lit) = pivot else { break };
            if let Some(mark) = self.marks.get_mut(lit.var()) {
                mark.seen = false;
                rule = mark.why;
            }
            open -= 1;
            if open == 0 {
                out.insert(0, lit.not());
                break;
            }
        }
        for lit in out.iter().skip(1) {
            if let Some(mark) = self.marks.get_mut(lit.var()) {
                mark.seen = false;
            }
        }
        let level = |lit: &Lit| self.marks.get(lit.var()).map_or(0, |mark| mark.depth);
        let next = out.iter().enumerate().skip(1);
        let next = next.max_by_key(|(_, lit)| level(lit));
        let (slot, jump) = next.map_or((0, 0), |(slot, lit)| (slot, level(lit)));
        if slot > 1 {
            out.swap(1, slot);
        }
        (out, jump)
    }

    pub(super) fn run(&mut self, most: usize) -> Found {
        self.back(0);
        self.head = 0;
        loop {
            if self.broken {
                return Found::No;
            }
            if let Some(clash) = self.spread() {
                if self.turns.is_empty() {
                    self.broken = true;
                    return Found::No;
                }
                self.tries += 1;
                if self.tries > most {
                    return Found::Unsure;
                }
                let (own, jump) = self.learn(clash);
                self.back(jump);
                self.step *= 1.05;
                let Some(first) = own.first().copied() else {
                    return Found::No;
                };
                let why = (own.len() > 1).then(|| self.add(own));
                self.set(first, why);
                continue;
            }
            let free = self
                .marks
                .iter()
                .enumerate()
                .filter(|(_, mark)| mark.value.is_none())
                .max_by(|a, b| a.1.heat.total_cmp(&b.1.heat).then(b.0.cmp(&a.0)));
            let Some((var, mark)) = free else {
                return Found::Yes;
            };
            let yes = Lit::yes(var);
            let lit = if mark.last { yes } else { yes.not() };
            self.turns.push(self.trail.len());
            self.set(lit, None);
        }
    }

    pub(super) fn both(&mut self, a: Lit, b: Lit) -> Lit {
        let out = self.var();
        self.rule(&[out.not(), a]);
        self.rule(&[out.not(), b]);
        self.rule(&[out, a.not(), b.not()]);
        out
    }

    pub(super) fn any(&mut self, lits: &[Lit]) -> Lit {
        if let [one] = lits {
            return *one;
        }
        let out = self.var();
        for lit in lits {
            self.rule(&[out, lit.not()]);
        }
        let mut all = lits.to_vec();
        all.push(out.not());
        self.rule(&all);
        out
    }

    pub(super) fn apart(&mut self, a: Lit, b: Lit) -> Lit {
        let out = self.var();
        self.rule(&[out.not(), a, b]);
        self.rule(&[out.not(), a.not(), b.not()]);
        self.rule(&[out, a.not(), b]);
        self.rule(&[out, a, b.not()]);
        out
    }
}
