#[derive(Clone, Copy, Default)]
pub(crate) struct Uses {
    forward: bool,
    backward: bool,
    repeated: bool,
}

impl Uses {
    pub(crate) fn add(&mut self, from: usize, to: usize) {
        let direction = if from < to {
            &mut self.forward
        } else {
            &mut self.backward
        };
        self.repeated |= *direction;
        *direction = true;
    }

    pub(crate) fn paired(self) -> bool {
        self.forward && self.backward && !self.repeated
    }
}
