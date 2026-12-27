use super::Broken;
use super::Findings;
use super::Keep;
use super::Library;
use super::LoadedProject;
use super::Show;
use super::Verified;
use super::Yard;
use super::absent;
use super::assume;
use super::code;
use super::contract;
use super::cut;
use super::domain_cache;
use super::dupe;
use super::engine;
use super::failures;
use super::find;
use super::gdt;
use super::judged;
use super::junction;
use super::laid;
use super::look_in;
use super::migrate;
use super::misses;
use super::moved;
use super::next;
use super::owed;
use super::pull;
use super::stale;
use super::stray;
use super::teeth;
use super::through;
use super::topo;
use super::train;
use super::unchecked;

pub(crate) fn check(
    file: &str,
    project: &LoadedProject,
    library: &Library,
    part: Option<&str>,
    swaps: &[(arc_design::Spot, f64)],
    show: Show<'_>,
    keep: Keep,
) -> Result<Verified, Broken> {
    let no_swaps = swaps.is_empty();
    let geo_shelf = no_swaps.then(domain_cache::GeoShelf::open).flatten();
    let (resolved, save_ctx) =
        domain_cache::load_or_solve(geo_shelf.as_ref(), library, part, swaps)?;
    let domain_cache::Resolved {
        design,
        bodies,
        cached_order,
        cached_misses,
        ..
    } = resolved;
    let has_cad = design.root.fact("cad").is_some();
    let drawn_override = part
        .is_some()
        .then(|| find::whole(library, part))
        .flatten()
        .filter(|all| has_cad || all.root.fact("cad").is_some())
        .map(|all| {
            let mut drawn = design.clone();
            arc_cad::handed(&all, &mut drawn);
            arc_cad::numbered(&all, &mut drawn, || find::item(library, part));
            drawn
        });
    let drawn = drawn_override.as_ref().unwrap_or(&design);
    let sheet_shown = has_cad && drawn_override.is_none();
    let sources = project.rule_sources();
    let compiled = project.compiled_rules();
    let (((seen, order), misses), (sheet, (sheets, (judged_res, (strays, runs))))) =
        crate::pool::join(
            || {
                crate::pool::join(
                    || {
                        let yard = Yard::new(&design, &bodies);
                        let order = cached_order.unwrap_or_else(|| yard.order());
                        (look_in(&design, &bodies, &yard), order)
                    },
                    || cached_misses.unwrap_or_else(|| misses(&bodies)),
                )
            },
            || {
                let sheet = sheet_shown.then(|| laid::compose(&design, &bodies));
                let rest = crate::pool::join(
                    || owed::gaps(drawn, &bodies),
                    || {
                        crate::pool::join(
                            || judged(&design, &bodies, &compiled),
                            || {
                                let mut s = stray::names(&design);
                                s.extend(stray::words(&design));
                                (s, engine::run(&design))
                            },
                        )
                    },
                );
                (sheet, rest)
            },
        );
    let mut seen = seen;
    if let Some(ctx) = save_ctx {
        domain_cache::store(ctx, &design, &bodies, &order, &misses);
    }
    if show.policy.no_i18n_warn {
        seen.notes.retain(|note| !crate::ask::note::is_i18n(note));
    }
    let judged = judged_res?;
    let mut broken = engine::problems(&design, &runs, &strays);
    broken.extend(pull::lost(&design));
    broken.extend(junction::dry(&design, &bodies));
    broken.extend(through::blind(&design, &bodies));
    broken.extend(project.lock_problems());
    let (spec_problems, spec_unchecked) = project.check_specs_on(&design);
    broken.extend(spec_problems);
    broken.extend(contract::check_on(&project.root, &design));
    let match_mode = if show.policy.strict_rules {
        arc_rules::MatchMode::All
    } else {
        arc_rules::MatchMode::Declared
    };
    for one in &compiled {
        for report in arc_rules::enforce_must_match(one, &design, &judged, match_mode) {
            broken.push(crate::folder::record::Problem {
                cause: crate::folder::record::Cause::Rule,
                file: report.file,
                line: report.line,
                at: report.text.trim().to_owned(),
                message: report.message,
                fix: report.fix,
            });
        }
        for report in arc_rules::dead_rule_checks(one) {
            seen.notes.push(crate::ask::note::Note {
                file: report.file,
                line: report.line,
                at: report.text.trim().to_owned(),
                message: report.message,
                fix: "reference a bound variable field so the rule verifies the design",
            });
        }
    }
    let mut skipped = unchecked::rules(&judged.idle);
    let near = unchecked::near(file, &sources);
    let bare = show.json && sources.is_empty() && near.is_none();
    if let Some(near) = near {
        skipped.push(near);
    }
    skipped.extend(spec_unchecked);
    skipped.extend(unchecked::list(&design, &runs));
    skipped.extend(unchecked::records(&design, &compiled, &judged.reached));
    skipped.append(&mut seen.open);
    show.policy
        .enforce(&design, skipped.len(), judged.verdicts.len(), &mut broken);
    let (failures, assumptions, next) = if keep == Keep::Sample {
        (Vec::new(), Vec::new(), Vec::new())
    } else {
        let failed = design.checks.iter().any(|check| !check.pass)
            || judged.verdicts.iter().any(|verdict| !verdict.pass);
        let failures = if failed && no_swaps {
            failures(library, part, (&compiled, &bodies))
        } else {
            Vec::new()
        };
        let assumptions = assume::list(&design, &judged.verdicts);
        let mut next = next::after_verify(&design, &failures, &assumptions);
        let astray = misses
            .first()
            .or_else(|| seen.clashes.first().map(|clash| &clash.a))
            .or_else(|| seen.notes.first().map(|note| &note.at));
        if let Some(at) = astray {
            next.insert(0, next::landing(file, &bodies, at));
        }
        next.retain(|_| next::can_change(file));
        let lost = absent(&design, &bodies, &|| moved(library, &design), &|| {
            laid::compose(&design, &bodies)
        });
        seen.notes.extend(lost);
        seen.notes.extend(stale(&design, library));
        seen.notes.extend(train::check(&design));
        seen.notes.extend(cut::check(&design, &bodies, &misses));
        seen.notes.extend(junction::check(&design, &bodies));
        seen.notes.extend(gdt::check(&design));
        seen.notes.extend(topo::check(&design, &bodies));
        seen.notes.extend(code::check(&design, &bodies));
        seen.notes.extend(teeth::check(&design));
        seen.notes.extend(dupe::check(&design, &bodies));
        seen.notes.extend(migrate::deprecations(&design));
        if bare {
            seen.notes.push(unchecked::bare(&design));
        }
        (failures, assumptions, next)
    };
    let prove = if show.policy.prove {
        let proofs = arc_prove::prove_design(file, &design);
        for item in proofs.iter().filter(|p| p.status == "counterexample") {
            broken.push(crate::folder::record::Problem {
                cause: crate::folder::record::Cause::Check,
                file: file.to_owned(),
                line: 1,
                at: item.path.clone(),
                message: format!("formal proof refuted `{}`: {}", item.check, item.detail),
                fix: "tighten tolerances or revise the check bound".to_owned(),
            });
        }
        let m6_audit = sheet.as_deref().map(|(sheet, _)| super::m6(sheet));
        Some(arc_prove::ProveOutput { proofs, m6_audit })
    } else {
        None
    };
    let findings = Findings {
        file,
        sheets: &sheets,
        order: &order,
        design: &design,
        bodies: &bodies,
        seen: &seen,
        misses: &misses,
        strays: &strays,
        judged: &judged,
        runs: &runs,
        broken: &broken,
        failures: &failures,
        unchecked: &skipped,
        assumptions: &assumptions,
        next: &next,
        prove: prove.as_ref(),
    };
    let pass = findings.pass();
    let certificate = prove.as_ref().map(|output| {
        let top = super::headroom::rank(&design, &judged.verdicts, 10)
            .into_iter()
            .map(|row| arc_prove::MarginEntry {
                rank: row.rank,
                path: row.path,
                detail: row.detail,
                margin_pct: row.margin_pct,
                delta: row.delta,
            })
            .collect();
        let outcome = if pass {
            arc_prove::VerifyOutcome::Pass
        } else {
            arc_prove::VerifyOutcome::Fail
        };
        let clashes = seen
            .clashes
            .iter()
            .map(|clash| arc_prove::ClashEntry {
                a: clash.a.clone(),
                b: clash.b.clone(),
                at: clash.at,
                depth_mm: clash.depth_mm,
                escape: clash.escape.clone(),
            })
            .collect();
        arc_prove::build_from_verify(file, &design, outcome, clashes, top, output)
    });
    let brief_m6 = (show.policy.brief && prove.is_none())
        .then(|| sheet.as_deref().map(|(sheet, _)| super::m6(sheet)))
        .flatten();
    let text = if keep == Keep::Sample {
        String::new()
    } else if show.policy.diagnostics {
        let all = findings.problems();
        let outcome = if pass {
            super::diagnostics::Outcome::Pass
        } else {
            super::diagnostics::Outcome::Fail
        };
        super::diagnostics::render_with_context(
            outcome,
            &all,
            &seen.notes,
            Some(library),
            &seen.clashes,
        )?
    } else if show.policy.brief {
        let all = findings.problems();
        let filtered = super::cascade::filter_with(&all, show.detail, show.policy.errors());
        let next_fix = (!pass)
            .then(|| {
                all.first()
                    .map(|p| p.fix.clone())
                    .or_else(|| next.first().cloned())
            })
            .flatten();
        let input = super::brief::SingleBrief {
            file,
            pass,
            bodies: bodies.len(),
            design: &design,
            verdicts: &judged.verdicts,
            clashes: &seen.clashes,
            proofs: prove.as_ref().map_or(&[], |p| p.proofs.as_slice()),
            m6: prove
                .as_ref()
                .and_then(|p| p.m6_audit.as_ref())
                .or(brief_m6.as_ref()),
            next_fix,
            suppressed: filtered.suppressed,
        };
        let fmt = if show.json {
            super::brief::Format::Json
        } else {
            super::brief::Format::Text
        };
        super::brief::render_single(input, fmt)?
    } else if show.json {
        findings.json(show)?
    } else {
        findings.text(show)
    };
    let failed = if pass || keep == Keep::Sample {
        Vec::new()
    } else {
        findings.problems()
    };
    Ok(Verified {
        text,
        pass,
        failed,
        built: (keep != Keep::Drop).then_some((design, bodies)),
        library: None,
        unchecked: skipped.len(),
        certificate,
        sheets,
        laid: sheet,
    })
}
