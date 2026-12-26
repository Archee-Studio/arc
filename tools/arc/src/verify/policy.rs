use super::decision;
use super::migrate;
use crate::folder::record::{Cause, Problem};
use arc_design::Design;

#[expect(
    clippy::struct_excessive_bools,
    reason = "CLI policy flags map directly to clap boolean options"
)]
#[derive(Clone, Copy, Default, clap::Args)]
pub(crate) struct Policy {
    #[arg(long, conflicts_with_all = ["fast","sweep"], help="Require at least one check or rule test per design and no unchecked items")]
    pub(crate) strict: bool,
    #[arg(long, conflicts_with_all = ["fast","sweep"], help="Fail when any rule matches zero parts or records")]
    pub(crate) strict_rules: bool,
    #[arg(long, conflicts_with_all = ["fast","sweep"], help="Fail on deprecated fields")]
    pub(crate) deny_deprecated: bool,
    #[arg(
        long,
        help = "Rank passing inequality checks and rule agreements by smallest relative margin"
    )]
    pub(crate) headroom: bool,
    #[arg(
        long,
        conflicts_with_all = ["fast", "sweep"],
        help = "Run interval branch-and-bound, tolerance-corner, SAT contradiction, and M6 sheet proofs"
    )]
    pub(crate) prove: bool,
    #[arg(
        long,
        conflicts_with_all = ["fast", "sweep", "solve", "drawing", "against", "to"],
        help = "Print a compact <=18-line unified engineering scorecard"
    )]
    pub(crate) brief: bool,
    #[arg(
        long,
        conflicts_with_all = ["fast", "sweep", "solve", "drawing", "against", "to", "fix"],
        help = "Report pure-AST quality metrics (provenance, check density, magic literals, line widths)"
    )]
    pub(crate) audit: bool,
    #[arg(
        long,
        help = "Show every error without suppressing downstream cascade echoes"
    )]
    pub(crate) all_errors: bool,
    #[arg(
        long,
        help = "Print structured diagnostics JSON with stable codes, spans, and provenance"
    )]
    pub(crate) diagnostics: bool,
    #[arg(long, help = "Suppress untranslated check-message i18n warnings")]
    pub(crate) no_i18n_warn: bool,
}

impl Policy {
    pub(crate) const fn errors(self) -> super::cascade::Errors {
        if self.all_errors {
            super::cascade::Errors::All
        } else {
            super::cascade::Errors::Suppress
        }
    }

    pub(crate) fn enforce(
        self,
        design: &Design,
        skipped: usize,
        rules: usize,
        problems: &mut Vec<Problem>,
    ) {
        let coverage = decision::Coverage {
            strict: self.strict,
            unchecked: skipped,
            tested: rules > 0 || !design.checks.is_empty(),
        };
        if !coverage.complete() {
            problems.push(Problem {
                cause: Cause::Check,
                file: design.file.clone(),
                line: 1,
                at: design.root.path.clone(),
                message: format!("ARC1001 incomplete verification ({skipped} unchecked)"),
                fix: "Run at least one check or rule and resolve all unchecked items".into(),
            });
        }
        if self.deny_deprecated {
            problems.extend(migrate::deprecations(design).into_iter().map(|n| Problem {
                cause: Cause::Text,
                file: n.file,
                line: n.line,
                at: n.at,
                message: n.message,
                fix: n.fix.into(),
            }));
        }
    }

    pub(crate) fn enforce_folder_rules(
        self,
        path: &str,
        unchecked: &std::collections::BTreeMap<String, Vec<crate::gap::unchecked::Unchecked>>,
        problems: &mut Vec<Problem>,
    ) {
        if !self.strict_rules {
            return;
        }
        for item in crate::gap::unchecked::merged(unchecked)
            .into_iter()
            .filter(|one| one.kind == crate::gap::unchecked::Skip::Rule)
        {
            problems.push(Problem {
                cause: Cause::Rule,
                file: path.to_owned(),
                line: 0,
                at: item.name,
                message: format!("rule matched nothing ({})", item.why),
                fix: "check the rule selector or remove --strict-rules".to_owned(),
            });
        }
    }
}

pub(super) fn gates(
    file: &str,
    design: &Design,
    order: &crate::show::steps::Order,
    unchecked: &[crate::gap::unchecked::Unchecked],
    witnesses: &[super::witness::PartWitness],
) -> Vec<Problem> {
    let mut out = Vec::new();
    for one in &order.stuck {
        let (found_file, line) = design.line(&one.nearest).unwrap_or((file, 0));
        let parts = one.bodies.join(", ");
        let witness = witnesses.iter().find(|w| w.part == one.nearest);
        let message = witness.map_or_else(
            || format!("no way in for {parts}; the assembly cannot be put together"),
            |w| format!("no way in for {parts}; {}", super::witness::format_one(w)),
        );
        let fix = witness.map_or_else(
            || {
                format!(
                    "open a side as wide as what must pass, move the shoulder that stops {}, or mark a ring or seal that opens `bends = true`",
                    one.nearest
                )
            },
            |w| {
                if let Some(enclosing) = &w.enclosing_body {
                    format!(
                        "split or open `{enclosing}` along `{}` (minimum clearance deficit {:.1} mm to free `{}`), or mark a flexible ring `bends = true`",
                        w.best_axis, w.overlap_mm, w.part
                    )
                } else if let Some(first) = w.blockers.first() {
                    format!(
                        "clear `{}` along `{}` by {:.1} mm ({} {:.1} mm, {} {:.1} mm) to free `{}`, or mark a flexible ring `bends = true`",
                        first.body,
                        w.best_axis,
                        first.overlap_mm,
                        first.u_axis,
                        first.u_overlap_mm,
                        first.v_axis,
                        first.v_overlap_mm,
                        w.part
                    )
                } else {
                    format!(
                        "open a side as wide as what must pass, move the stop on `{}`, or mark a ring or seal that opens `bends = true`",
                        one.nearest
                    )
                }
            },
        );
        out.push(Problem {
            cause: Cause::Assembly,
            file: found_file.to_owned(),
            line,
            at: parts,
            message,
            fix,
        });
    }
    for one in unchecked
        .iter()
        .filter(|one| one.kind == crate::gap::unchecked::Skip::Strength)
    {
        out.push(Problem {
            cause: Cause::Strength,
            file: file.to_owned(),
            line: 0,
            at: one.name.clone(),
            message: format!("strength is not proven: {}", one.why),
            fix: one.fix.clone().unwrap_or_else(|| {
                "use the library sum for this load so its proof stands behind the number".to_owned()
            }),
        });
    }
    out
}
