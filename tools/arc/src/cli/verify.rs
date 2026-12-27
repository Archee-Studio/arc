use super::Stop;
use super::Verb;
use crate::Outcome;
use crate::change;
use crate::lift;
use crate::show::render;
use crate::tune::solve;
use crate::tune::sweep;
use crate::verify;
use crate::verify::{Detail, Show};

fn has_change(rules: &[String]) -> bool {
    rules.iter().any(|path| {
        if path.starts_with("std/") {
            return false;
        }
        if change::listed(path) {
            return true;
        }
        let Some(text) = crate::folder::find::file(path) else {
            return true;
        };
        let source = arc_syntax::Source::new(path.as_str(), text);
        let (file, reports) = arc_syntax::parse(&source);
        !file.changes.is_empty() || (!reports.is_empty() && file.rules.is_empty())
    })
}

fn broken_slim(
    broken: crate::folder::find::Broken,
    detail: Detail,
    errors: verify::CascadeErrors,
) -> crate::folder::find::Broken {
    match (broken, detail, errors) {
        (
            crate::folder::find::Broken::Text(reports),
            Detail::Slim,
            verify::CascadeErrors::Suppress,
        ) => {
            let (kept, _, _, _) = verify::filter_reports(reports, verify::CascadeErrors::Suppress);
            crate::folder::find::Broken::Text(kept)
        }
        (other, _, _) => other,
    }
}

fn broken_text(
    broken: crate::folder::find::Broken,
    detail: Detail,
    errors: verify::CascadeErrors,
) -> String {
    match (broken, detail, errors) {
        (
            crate::folder::find::Broken::Text(reports),
            Detail::Slim,
            verify::CascadeErrors::Suppress,
        ) => verify::shown_reports(reports, verify::CascadeErrors::Suppress),
        (other, _, _) => other.shown(),
    }
}

pub(super) fn fast(verb: Verb, detail: Detail) -> Result<(String, bool), Stop> {
    let Verb::Verify {
        file,
        rules,
        part,
        params,
        policy,
        json,
        only,
        ..
    } = verb
    else {
        return Err(Stop::Told(
            "give a command, or run `arc --help`\n".to_owned(),
        ));
    };
    let mode = if json {
        verify::FastMode::Json
    } else {
        verify::FastMode::Text
    };
    let headroom_mode = if policy.headroom {
        verify::HeadroomMode::Ranked
    } else {
        verify::HeadroomMode::Summary
    };
    let errors = policy.errors();
    let resolved_params = super::dispatch::params::resolve(params.as_deref())?;
    let view = verify::FastView {
        mode,
        detail,
        only: &only,
        headroom: headroom_mode,
        errors,
        diagnostics: policy.diagnostics,
    };
    match verify::fast(
        &file,
        &rules,
        part.as_deref(),
        resolved_params
            .as_ref()
            .map(super::dispatch::params::ResolvedParams::as_str),
        view,
    ) {
        Ok(done) => Ok(done),
        Err(broken) if policy.diagnostics => {
            Err(Stop::Json(verify::diagnostics_broken(broken, &file)?))
        }
        Err(broken) if json => Err(Stop::Json(broken_slim(broken, detail, errors).json(&file)?)),
        Err(broken) => Err(Stop::Told(broken_text(broken, detail, errors))),
    }
}

pub(super) fn solved(verb: Verb) -> Result<(String, bool), Stop> {
    let Verb::Verify {
        file,
        rules,
        part,
        params,
        solve: Some(spec),
        json,
        ..
    } = verb
    else {
        return Err(Stop::Told(
            "give a command, or run `arc --help`\n".to_owned(),
        ));
    };
    let mode = if json {
        solve::Mode::Json
    } else {
        solve::Mode::Text
    };
    let resolved_params = super::dispatch::params::resolve(params.as_deref())?;
    match solve::run(
        &file,
        &rules,
        part.as_deref(),
        &spec,
        resolved_params
            .as_ref()
            .map(super::dispatch::params::ResolvedParams::as_str),
        mode,
    ) {
        Ok(done) => Ok(done),
        Err(broken) if json => Err(Stop::Json(broken.json(&file)?)),
        Err(broken) => Err(Stop::Told(broken.shown())),
    }
}

pub(super) fn swept(verb: Verb) -> Result<(String, bool), Stop> {
    let Verb::Verify {
        file,
        part,
        params,
        sweep: Some(spec),
        json,
        ..
    } = verb
    else {
        return Err(Stop::Told(
            "give a command, or run `arc --help`\n".to_owned(),
        ));
    };
    let mode = if json {
        sweep::Mode::Json
    } else {
        sweep::Mode::Text
    };
    let resolved_params = super::dispatch::params::resolve(params.as_deref())?;
    match sweep::run(
        &file,
        part.as_deref(),
        &spec,
        resolved_params
            .as_ref()
            .map(super::dispatch::params::ResolvedParams::as_str),
        mode,
    ) {
        Ok(done) => Ok(done),
        Err(broken) if json => Err(Stop::Json(broken.json(&file)?)),
        Err(broken) => Err(Stop::Told(broken.shown())),
    }
}

pub(super) fn json(verb: Verb, detail: Detail) -> Result<(String, bool), Stop> {
    let Verb::Verify {
        file,
        rules,
        part,
        against,
        score,
        params,
        mut policy,
        fix,
        only,
        cert,
        m6_patch,
        ..
    } = verb
    else {
        return Err(Stop::Told(
            "give a command, or run `arc --help`\n".to_owned(),
        ));
    };
    if cert.is_some() {
        policy.prove = true;
    }
    if fix {
        verify::migrate(&file, &rules, verify::Migration::default())?;
        verify::tidy(&file, &rules)?;
        verify::carry(&file, part.as_deref())?;
    }
    let show = Show {
        policy,
        json: true,
        only: &only,
        detail,
    };
    let keep = if against.is_some() || m6_patch {
        verify::Keep::Built
    } else {
        verify::Keep::Drop
    };
    let resolved_params = super::dispatch::params::resolve(params.as_deref())?;
    let errors = policy.errors();
    let checked = match verify::verify_with(
        &file,
        &rules,
        part.as_deref(),
        show,
        resolved_params
            .as_ref()
            .map(super::dispatch::params::ResolvedParams::as_str),
        keep,
    ) {
        Ok(checked) => checked,
        Err(broken) if policy.diagnostics => {
            return Err(Stop::Json(verify::diagnostics_broken(broken, &file)?));
        }
        Err(broken) => return Err(Stop::Json(broken_slim(broken, detail, errors).json(&file)?)),
    };
    if let (Some(cert_path), Some(certificate)) = (cert.as_deref(), checked.certificate.as_ref()) {
        arc_prove::write_certificate(std::path::Path::new(cert_path), certificate)
            .map_err(Stop::Told)?;
    }
    if m6_patch {
        let Some((design, bodies)) = checked.built.as_ref() else {
            return Err(Stop::Told(
                "--m6-patch needs one .arcl file, not a folder\n".to_owned(),
            ));
        };
        let laid = crate::folder::cache::laid::compose(design, bodies);
        let report = verify::m6_patch::audit_and_patch(&laid.0);
        let text = verify::m6_patch::render_json(&report).map_err(Stop::Told)?;
        return Ok((text, checked.pass && report.clean));
    }
    let shown = if score {
        lift::Score::Shown
    } else {
        lift::Score::Plain
    };
    match (against.as_deref(), checked.built.as_ref()) {
        (Some(sheet), Some((design, bodies))) => {
            let (text, agrees) = lift::merge_against(&checked.text, design, bodies, sheet, shown)?;
            Ok((text, checked.pass && agrees))
        }
        (Some(_), None) => Err(Stop::Told(
            "--against needs one .arcl file, not a folder\n".to_owned(),
        )),
        (None, _) => Ok((checked.text, checked.pass)),
    }
}

pub(super) fn plain(verb: Verb, detail: Detail) -> Outcome {
    let Verb::Verify {
        file,
        rules,
        part,
        drawing,
        against,
        score,
        params,
        mut policy,
        fix,
        json,
        only,
        to,
        out,
        cert,
        m6_patch,
        ..
    } = verb
    else {
        return Err("give a command, or run `arc --help`\n".to_owned());
    };
    if cert.is_some() {
        policy.prove = true;
    }
    if lift::drawn(&file) {
        return if !has_change(&rules) {
            let way = if json {
                lift::Way::Json
            } else {
                lift::Way::Text
            };
            lift::review(&file, way)
        } else {
            change::check(&file, &rules)
        };
    }
    let fixed = if fix {
        let mut tidied = verify::migrate(&file, &rules, verify::Migration::default())?;
        tidied.push_str(&verify::tidy(&file, &rules)?);
        tidied.push_str(&verify::carry(&file, part.as_deref())?);
        tidied
    } else {
        String::new()
    };
    let show = Show {
        policy,
        json: false,
        only: &only,
        detail,
    };
    let keep = if against.is_some() || drawing.is_some() || !to.is_empty() || m6_patch {
        verify::Keep::Built
    } else {
        verify::Keep::Drop
    };
    let resolved_params = super::dispatch::params::resolve(params.as_deref())?;
    let param_path = resolved_params
        .as_ref()
        .map(super::dispatch::params::ResolvedParams::as_str);
    let errors = policy.errors();
    let checked = verify::verify_with(&file, &rules, part.as_deref(), show, param_path, keep)
        .map_err(|broken| {
            if policy.diagnostics {
                verify::diagnostics_broken(broken, &file).unwrap_or_else(|err| err)
            } else {
                broken_text(broken, detail, errors)
            }
        })?;
    let (wrote, written) = if to.is_empty() {
        (String::new(), true)
    } else {
        let (forms, dossiers) = render::asked(&to, None);
        let writes = render::Writes {
            export: render::Export {
                forms: &forms,
                dossiers: &dossiers,
                pmi: false,
            },
            out: out.as_deref(),
        };
        let done = match (checked.built.as_ref(), checked.library.as_ref()) {
            (Some((design, bodies)), Some(library)) => render::along(
                &file,
                part.as_deref(),
                param_path,
                library,
                (design, bodies),
                writes,
            )
            .map(|text| {
                let ok = render::complete(&text);
                (text, ok)
            }),
            _ => render::render(&file, writes.export, None, param_path, out.clone()),
        };
        done.unwrap_or_else(|told| (told, false))
    };
    let cert_line = if let (Some(cert_path), Some(certificate)) =
        (cert.as_deref(), checked.certificate.as_ref())
    {
        arc_prove::write_certificate(std::path::Path::new(cert_path), certificate)?;
        format!("certificate: {cert_path}\n")
    } else {
        String::new()
    };
    let (drawn, same) = match drawing.as_deref() {
        Some(sheet) => render::same(&file, part.as_deref(), sheet, param_path)?,
        None => (String::new(), true),
    };
    let (m6_line, m6_ok) = if m6_patch {
        let Some((design, bodies)) = checked.built.as_ref() else {
            return Err("--m6-patch needs one .arcl file, not a folder\n".to_owned());
        };
        let laid = crate::folder::cache::laid::compose(design, bodies);
        let report = verify::m6_patch::audit_and_patch(&laid.0);
        (verify::m6_patch::render_text(&report), report.clean)
    } else if let (Some(_), Some((design, bodies))) = (drawing.as_deref(), checked.built.as_ref()) {
        let laid = crate::folder::cache::laid::compose(design, bodies);
        let report = arc_cad::audit_m6(&laid.0);
        let (b, t, f, d) = report.counts();
        (
            format!(
                "m6: {} ({} findings: {b} balloon, {t} text, {f} frame, {d} duplicate)\n",
                if report.is_clean() { "clean" } else { "issues" },
                report.total()
            ),
            true,
        )
    } else {
        (String::new(), true)
    };
    let shown = if score {
        lift::Score::Shown
    } else {
        lift::Score::Plain
    };
    let (judged, agrees) = match (against.as_deref(), checked.built.as_ref()) {
        (Some(sheet), Some((design, bodies))) => {
            let scored = lift::against_built(design, bodies, sheet, shown)?;
            (scored.text, scored.judged.pass)
        }
        (Some(_), None) => {
            return Err("--against needs one .arcl file, not a folder\n".to_owned());
        }
        (None, _) => (String::new(), true),
    };
    let text = format!(
        "{fixed}{}{wrote}{drawn}{m6_line}{judged}{cert_line}",
        checked.text
    );
    Ok((text, checked.pass && written && same && agrees && m6_ok))
}
