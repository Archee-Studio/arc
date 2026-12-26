use std::collections::BTreeSet;

use acadrust::CadDocument;
use arc_geom::sheet::ops::Dropped;
use arc_geom::sheet::{Diff, quoted};
use arc_syntax::Lines as _;

use super::mend::mend;
use super::sheet::Sheet;
use crate::change::sizes::radii;
use crate::change::text::tell;

const SAID_MOST: usize = 400;
const HANDLES_MOST: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetCheck {
    Unread,
    Saved,
    SizeText,
    SizePicture,
    SizeEnds,
    HatchEdge,
    RadiusText,
}

impl SheetCheck {
    const fn fix(self) -> &'static str {
        match self {
            Self::Unread => "ask for the drawing saved again in a CAD program",
            Self::Saved => "make the edit another way",
            Self::SizeText => "make the text and the measured size agree",
            Self::SizePicture => "delete this size and draw it again",
            Self::SizeEnds => "edit what the size measures in the same batch",
            Self::HatchEdge => "edit the hatch in the same batch as its outline",
            Self::RadiusText => "edit the text in the same batch if it speaks of this shape",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doubt {
    Dropped(Dropped),
    LeftBehind {
        handles: Vec<String>,
        mends: Vec<String>,
        loose: Vec<String>,
    },
    Busy {
        handles: Vec<String>,
    },
    Outside {
        handles: Vec<String>,
    },
    Failed {
        check: SheetCheck,
        handle: Option<String>,
        said: String,
    },
}

impl Doubt {
    pub(in crate::change) const fn withholds(&self) -> bool {
        match self {
            Self::Dropped(_)
            | Self::Failed {
                check: SheetCheck::Unread | SheetCheck::Saved,
                ..
            } => true,
            Self::LeftBehind { .. }
            | Self::Busy { .. }
            | Self::Outside { .. }
            | Self::Failed { .. } => false,
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Dropped(own) => {
                let at = if own.target.is_empty() {
                    String::new()
                } else {
                    format!(" on {}", quoted(&own.target, SAID_MOST))
                };
                format!(
                    "op {}{at} was dropped: {}; fix this op or leave it out",
                    quoted(&own.op, SAID_MOST),
                    quoted(&own.reason, SAID_MOST)
                )
            }
            Self::LeftBehind {
                handles,
                mends,
                loose,
            } => {
                let mut out = format!(
                    "a size or leader sat on what changed and did not follow: {}",
                    listed(handles)
                );
                if !mends.is_empty() {
                    let ops = mends.join(", ");
                    out.push_str("; to make them follow, add these ops to the same batch: ");
                    out.push_str(&ops);
                }
                if !loose.is_empty() {
                    let own = listed(loose);
                    out.push_str("; no edge shows where ");
                    out.push_str(&own);
                    out.push_str(
                        " should go: if the person asked to remove what it sat on, leave ",
                    );
                    out.push_str(&own);
                    out.push_str(" as it is and tell them, the draft is right; if you redrew that part, put the end of a size on the new edge with `set_dim` (`from` or `to`), the tip of a leader with `set_note` (`index` 0 and `to`)");
                }
                out
            }
            Self::Busy { handles } => format!(
                "the person is working on {}; leave those out, or let the person decide",
                listed(handles)
            ),
            Self::Outside { handles } => format!(
                "this reaches outside the area the person marked: {}; keep the edit inside it, or if the work needs more room leave the draft for the person to allow",
                listed(handles)
            ),
            Self::Failed { check, said, .. } => {
                format!(
                    "a check failed: {}; {}",
                    quoted(said, SAID_MOST),
                    check.fix()
                )
            }
        }
    }
}

fn listed(handles: &[String]) -> String {
    let shown = handles.iter().take(HANDLES_MOST).map(String::as_str);
    let mut out = shown.collect::<Vec<_>>().join(" ");
    let left = handles.len().saturating_sub(HANDLES_MOST);
    if left > 0 {
        out.add(format_args!(" and {left} more"));
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Direct,
    Draft(Vec<Doubt>),
}

impl Verdict {
    #[must_use]
    pub fn doubts(&self) -> &[Doubt] {
        match self {
            Self::Direct => &[],
            Self::Draft(all) => all,
        }
    }

    pub(in crate::change) fn withholds(&self) -> bool {
        self.doubts().iter().any(Doubt::withholds)
    }

    pub(in crate::change) fn add(&mut self, doubt: Doubt) {
        match self {
            Self::Direct => *self = Self::Draft(vec![doubt]),
            Self::Draft(all) => all.push(doubt),
        }
    }

    pub(in crate::change) fn text(&self) -> String {
        let mut out = String::new();
        match self {
            Self::Direct => out.line(format_args!("verdict: direct")),
            Self::Draft(all) => {
                let ending = if self.withholds() {
                    ", and no new file"
                } else {
                    ""
                };
                out.line(format_args!("verdict: draft{ending}, because"));
                for own in all {
                    out.line(format_args!("* {}", own.text()));
                }
            }
        }
        out
    }
}

fn busy(sheet: &Sheet, handles: &[&str]) -> Vec<String> {
    let (old, new): (&CadDocument, &CadDocument) = (sheet.before(), &sheet.doc);
    let touched = sheet.touched();
    let same = |name: &str| old.layers.get(name) == new.layers.get(name);
    let wanted = handles
        .iter()
        .filter_map(|own| u64::from_str_radix(own.trim(), 16).ok());
    let wanted: BTreeSet<u64> = wanted.collect();
    wanted
        .into_iter()
        .filter(|own| {
            touched.contains(own)
                || old
                    .get_entity((*own).into())
                    .is_some_and(|entity| !same(&entity.common().layer))
        })
        .map(|own| format!("{own:X}"))
        .collect()
}

pub(in crate::change) fn judged(
    sheet: &Sheet,
    dropped: &[Dropped],
    diff: &Diff,
    handles: &[&str],
) -> Verdict {
    let mut out = Verdict::Direct;
    if sheet.unread() > 0 {
        out.add(Doubt::Failed {
            check: SheetCheck::Unread,
            handle: None,
            said: format!(
                "{} could not be read, so writing the drawing would lose them",
                tell::many(sheet.unread(), "record")
            ),
        });
    }
    for own in dropped {
        out.add(Doubt::Dropped(own.clone()));
    }
    let mut left = diff.left.clone();
    let mut failed = Vec::new();
    let notes = tell::notes(sheet.before(), &sheet.doc).into_iter();
    for note in notes.chain(radii::notes(sheet.before(), &sheet.doc)) {
        let handle = format!("{:X}", note.handle);
        match note.fault {
            tell::Fault::None => {}
            tell::Fault::Left => {
                if !left.contains(&handle) {
                    left.push(handle);
                }
            }
            tell::Fault::Failed(check) => failed.push(Doubt::Failed {
                check,
                handle: Some(handle),
                said: note.text,
            }),
        }
    }
    if !left.is_empty() {
        let (mut mends, mut loose) = (Vec::new(), Vec::new());
        for own in left.iter().take(HANDLES_MOST) {
            match mend(sheet.before(), &sheet.doc, own) {
                Some(op) => mends.push(op),
                None => loose.push(own.clone()),
            }
        }
        out.add(Doubt::LeftBehind {
            handles: left,
            mends,
            loose,
        });
    }
    let busy = busy(sheet, handles);
    if !busy.is_empty() {
        out.add(Doubt::Busy { handles: busy });
    }
    for own in failed {
        out.add(own);
    }
    out
}

#[cfg(test)]
#[path = "verdict.test.rs"]
mod tests;
