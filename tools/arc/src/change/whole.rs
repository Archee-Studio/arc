use arc_syntax::{Act, Deed};

use super::find::{Found, Target};
use super::give::Given;
use super::want::Done;
use crate::change::doc::sheet::Sheet;
use crate::change::layout::align;
use crate::change::text::number;

pub(super) const fn whole(act: &Act) -> bool {
    matches!(act.deed, Deed::Align | Deed::Renumber)
}

pub(super) fn deed(
    sheet: &mut Sheet,
    deed: Deed,
    found: &[Found],
    given: &Given,
) -> Done<Vec<String>> {
    let chosen = found.iter().map(|own| match own.target {
        Target::Balloon(key) => Ok(key),
        _ => Err(format!(
            "`{}` works on part numbers; write `for b in balloon`",
            deed.text()
        )),
    });
    let chosen: Vec<_> = chosen.collect::<Result<_, _>>()?;
    match deed {
        Deed::Align => align::align(&mut sheet.doc, &chosen, given),
        _ => number::renumber(&mut sheet.doc, &chosen, given),
    }
}
