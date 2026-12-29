use crate::lower::Quantity;
use arc_kernel::solid::V3;

use crate::layout::marks::measure::{Seat, Size, Tape, times};
pub(crate) use crate::project::part::thread::Thread;

impl Tape<'_> {
    pub(crate) fn threaded(&mut self, seat: &Seat<'_>) -> bool {
        let own = |thread: &&Thread| thread.path == seat.node.path;
        let Some(thread) = self.threads.iter().find(own) else {
            return false;
        };
        let (from, to) = thread.ends();
        let start = self.sizes.len();
        self.round(seat, "d", (from, to), &Quantity::length(2.0 * thread.major));
        if let Some(Size::Round {
            label, from, to, ..
        }) = self.sizes.get_mut(start)
        {
            let suffix = if thread.blind(&seat.pose, self.body) {
                format!("-{}", thread.deep())
            } else if thread.hole
                && self.thru
                && crate::layout::marks::measure::pack::spans_host(self.body, *from, *to)
            {
                " THRU".to_owned()
            } else {
                String::new()
            };
            *label = format!("{}{}{suffix}", times(seat.copies()), thread.label);
        }
        if !thread.hole {
            let ends = (V3::X * from, V3::X * to);
            self.span(seat, "thread", ends, self.written.length(to - from));
            if let Some(whole) = seat.number("length") {
                let label = self.label(seat.node, "length", whole);
                self.span(seat, "length", (V3::default(), V3::X * whole.base), label);
            }
        }
        true
    }
}
