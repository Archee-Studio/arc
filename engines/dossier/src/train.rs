use arc_design::{at_peak, columns};

use super::book::Book;
use super::piece::{Cell, Role, Run};
use super::speech::capital;

const LEAST: usize = 2;
const SAID: &str = include_str!("train.txt");

pub(super) fn table(book: &mut Book<'_, '_>) {
    let page = book.page;
    let root = &page.design.root;
    let found = columns(root, root.hint("cad", "shafts"));
    if found.len() < LEAST {
        return;
    }
    let speech = page.speech;
    let rows = found.iter().map(|(name, spin)| {
        let told = |base: f64, name: &str| -> Cell {
            let factor = arc_syntax::unit(name).map_or(1.0, |unit| unit.factor);
            let text = speech.digits(&(base / factor).to_string());
            Run::text(format!("{text} {}", speech.unit(name)))
        };
        let known = speech.known(&format!("{name} [axis]"));
        let name = known.map_or_else(|| capital(&speech.say(name)), str::to_owned);
        vec![
            Run::text(name),
            told(spin.power(), "kW"),
            told(spin.speed, "rpm"),
            told(spin.torque, "Nm"),
        ]
    });
    let said: Vec<&str> = SAID.lines().collect();
    let [plain, peak, heads @ ..] = said.as_slice() else {
        return;
    };
    let title = book.say(if at_peak(root) { peak } else { plain });
    let rows = rows.collect();
    let heads = book.heads(heads);
    book.table((Role::Summary, title), (&[3, 2, 2, 2], heads), rows);
}

#[cfg(test)]
#[path = "train.test.rs"]
mod tests;
