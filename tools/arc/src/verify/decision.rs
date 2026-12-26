pub(crate) struct Evidence {
    pub(crate) clashes: usize,
    pub(crate) crossed: usize,
    pub(crate) misses: usize,
    pub(crate) strays: usize,
    pub(crate) broken: usize,
    pub(crate) locked: usize,
    pub(crate) unproven: usize,
    pub(crate) checks: bool,
    pub(crate) rules: bool,
}

impl Evidence {
    pub(crate) fn pass(&self) -> bool {
        self.clashes == 0
            && self.crossed == 0
            && self.misses == 0
            && self.strays == 0
            && self.broken == 0
            && self.locked == 0
            && self.unproven == 0
            && self.checks
            && self.rules
    }
}

pub(crate) struct Coverage {
    pub(crate) strict: bool,
    pub(crate) unchecked: usize,
    pub(crate) tested: bool,
}

impl Coverage {
    pub(crate) const fn complete(&self) -> bool {
        !self.strict || (self.unchecked == 0 && self.tested)
    }
}
