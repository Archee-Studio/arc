mod report;
mod spec;

use std::path::Path;

use arc_design::{Ask, Lever, Library, PartMemo, Spot, Study, Value, attempt_with_memo};
use arc_rules::CompiledRules;
use arc_syntax::{Dims, Expr, ExprKind, Member, Source, Unit, parse};
use rayon::prelude::{
    IndexedParallelIterator as _, IntoParallelIterator as _, ParallelIterator as _,
};

use crate::folder::find::Broken;
use crate::folder::project::{FsStore, LoadedProject, SolveMode, solve_library};
use crate::tune::params::{
    RawTerm, display_unit, format_quantity, load as load_params, parse_term, resolve_spot,
    resolve_term, study,
};
use report::{EvalRow, build_report, evaluate, format_text};
use spec::{SolveSpec, parse_spec, sample_range};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Text,
    Json,
}

struct NumericCtx<'a> {
    library: &'a Library,
    part: Option<&'a str>,
    base_swaps: &'a [(Spot, f64)],
    spot: Spot,
    unit: Option<&'a Unit>,
    rules: &'a [CompiledRules],
}

fn eval_numeric(
    ctx: &NumericCtx<'_>,
    index: usize,
    value: f64,
    memo: &mut PartMemo,
) -> Result<EvalRow, Broken> {
    let mut swaps = ctx.base_swaps.to_vec();
    if let Some((_, slot)) = swaps.iter_mut().find(|(known, _)| *known == ctx.spot) {
        *slot = value;
    } else {
        swaps.push((ctx.spot, value));
    }
    let ask = Ask {
        swaps,
        study: false,
        light: false,
        hints: &crate::engine::ENGINE_HINTS,
    };
    let (design, bodies) =
        attempt_with_memo(ctx.library, ctx.part, &ask, memo).map_err(Broken::Text)?;
    let display = format_quantity(value, ctx.unit);
    evaluate(index, Some(value), display, &design, &bodies, ctx.rules)
}

fn run_numeric(
    library: &Library,
    part: Option<&str>,
    base_swaps: &[(Spot, f64)],
    spot: Spot,
    unit: Option<&Unit>,
    values: &[f64],
    rules: &[CompiledRules],
) -> Result<Vec<EvalRow>, Broken> {
    let ctx = NumericCtx {
        library,
        part,
        base_swaps,
        spot,
        unit,
        rules,
    };
    let workers = crate::pool::workers();
    if workers <= 1 || values.len() < 4 {
        let mut memo = PartMemo::new();
        return values
            .iter()
            .enumerate()
            .map(|(index, &value)| eval_numeric(&ctx, index, value, &mut memo))
            .collect();
    }
    let Some(&first_val) = values.first() else {
        return Ok(Vec::new());
    };
    crate::pool::init();
    let mut seed_memo = PartMemo::new();
    let first_row = eval_numeric(&ctx, 0, first_val, &mut seed_memo)?;
    let seed_ref = &seed_memo;
    let ctx_ref = &ctx;
    let mut rows: Vec<EvalRow> = values
        .iter()
        .enumerate()
        .skip(1)
        .collect::<Vec<_>>()
        .into_par_iter()
        .with_max_len(1)
        .map_init(
            || seed_ref.clone(),
            |memo, (index, &value)| eval_numeric(ctx_ref, index, value, memo),
        )
        .collect::<Result<Vec<_>, Broken>>()?;
    rows.push(first_row);
    rows.sort_unstable_by_key(|row| row.index);
    Ok(rows)
}

struct TextTarget {
    file_index: usize,
    start: usize,
    end: usize,
}

fn member_expr<'a>(member: &'a Member, name: &str) -> Option<&'a Expr> {
    match member {
        Member::In(input) if input.name.text == name => input.value.as_ref(),
        Member::Let(field) | Member::Set(field) if field.name.text == name => Some(&field.value),
        _ => None,
    }
}

fn find_text_target(
    library: &Library,
    part: Option<&str>,
    key: &str,
) -> Result<TextTarget, String> {
    let (want_part, want_name) = match key.rsplit_once('.') {
        Some((head, tail)) => (Some(head), tail),
        None => (part, key),
    };
    let mut matches: Vec<TextTarget> = Vec::new();
    for (file_index, loaded) in library.files.iter().enumerate() {
        let source = Source::new(loaded.source.name.as_str(), loaded.source.text.as_str());
        let (parsed, reports) = parse(&source);
        if !reports.is_empty() {
            continue;
        }
        for candidate_part in &parsed.parts {
            if let Some(target_part) = want_part
                && candidate_part.name.text != target_part
            {
                continue;
            }
            for member in &candidate_part.members {
                if let Some(expr) = member_expr(member, want_name)
                    && matches!(expr.kind, ExprKind::Text(_))
                {
                    matches.push(TextTarget {
                        file_index,
                        start: expr.span.start,
                        end: expr.span.end,
                    });
                }
            }
        }
    }
    match matches.as_slice() {
        [only] => Ok(TextTarget {
            file_index: only.file_index,
            start: only.start,
            end: only.end,
        }),
        [] => Err(format!("unknown text input `{key}`\n")),
        _ => Err(format!(
            "ambiguous text input `{key}`; use `part.name` or --part\n"
        )),
    }
}

fn run_text(
    file: &str,
    library: &Library,
    part: Option<&str>,
    base_swaps: &[(Spot, f64)],
    key: &str,
    items: &[String],
    rules: &[CompiledRules],
) -> Result<Vec<EvalRow>, Broken> {
    let target = find_text_target(library, part, key).map_err(Broken::Plain)?;
    let orig_loaded = library
        .files
        .get(target.file_index)
        .ok_or_else(|| Broken::Plain(format!("missing source for `{key}`\n")))?;
    let target_name = orig_loaded.source.name.as_str();
    let orig_text = orig_loaded.source.text.as_str();
    let prefix = orig_text.get(..target.start).unwrap_or("");
    let suffix = orig_text.get(target.end..).unwrap_or("");
    let mut rows = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let replacement = format!("{item:?}");
        let rewritten = format!("{prefix}{replacement}{suffix}");
        let modified = Library::load(file, &|name| {
            if name == target_name {
                Some(rewritten.clone())
            } else {
                library
                    .files
                    .iter()
                    .find(|f| f.source.name == name)
                    .map(|f| f.source.text.clone())
                    .or_else(|| crate::folder::find::file(name))
            }
        })
        .map_err(Broken::Text)?;
        let (design, bodies) = solve_library(&modified, part, base_swaps, SolveMode::Full)?;
        rows.push(evaluate(
            index,
            None,
            item.clone(),
            &design,
            &bodies,
            rules,
        )?);
    }
    Ok(rows)
}

const MAX_HINT_LEVERS: usize = crate::suggest::MAX_AVAILABLE;

fn strip_root(path: &str) -> &str {
    path.split_once('.').map_or(path, |(_, rest)| rest)
}

fn number_levers(study: &Study) -> Vec<String> {
    let mut names: Vec<String> = study
        .levers
        .iter()
        .filter(|lever| matches!(lever.value, Value::Number(_)))
        .filter_map(|lever| lever.paths.first().map(|p| strip_root(p).to_owned()))
        .collect();
    names.sort_unstable_by(|a, b| {
        a.matches('.')
            .count()
            .cmp(&b.matches('.').count())
            .then_with(|| a.cmp(b))
    });
    names.dedup();
    names
}

fn available_inputs(names: &[String]) -> String {
    let shown: Vec<&str> = names
        .iter()
        .take(MAX_HINT_LEVERS)
        .map(String::as_str)
        .collect();
    format!(
        "    available inputs: {}\n",
        crate::suggest::format_available(&shown, names.len())
    )
}

fn last_name(path: &str) -> &str {
    path.rsplit('.').next().unwrap_or(path)
}

fn meant<'n>(key: &str, names: &'n [String]) -> Option<&'n str> {
    let last = crate::suggest::best(last_name(key), names.iter().map(|name| last_name(name)));
    let last = last.unwrap_or_else(|| last_name(key));
    names
        .iter()
        .map(String::as_str)
        .filter(|name| last_name(name) == last)
        .min_by_key(|name| crate::suggest::damerau_levenshtein(key, name))
}

fn resolve_solve_spot(study: &Study, key: &str) -> Result<(Spot, Dims), String> {
    let unfit = match resolve_spot(study, key) {
        Ok(found) => return Ok(found),
        Err(err) => err,
    };
    if key.contains('.') {
        let suffix = format!(".{key}");
        let matches: Vec<&Lever> = study
            .levers
            .iter()
            .filter(|lever| lever.paths.iter().any(|path| path.ends_with(&suffix)))
            .collect();
        match matches.as_slice() {
            [only] => {
                let dims = only
                    .value
                    .number()
                    .map(|q| q.dims)
                    .ok_or_else(|| format!("`{key}` is not a numeric input\n"))?;
                return Ok((only.spot, dims));
            }
            [] => {}
            many => {
                let paths: Vec<&str> = many
                    .iter()
                    .filter_map(|lever| lever.paths.first().map(String::as_str))
                    .take(MAX_HINT_LEVERS)
                    .collect();
                return Err(format!(
                    "ambiguous parameter `{key}` matches {}\n    fix: use a fuller path\n    syntax: `--solve \"param=lo..hi[:step]\"`\n",
                    paths.join(", ")
                ));
            }
        }
    }
    let known = study.levers.iter().any(|lever| {
        lever
            .paths
            .iter()
            .any(|path| path == key || path.rsplit('.').next() == Some(key))
    });
    if known {
        return Err(unfit);
    }
    let names = number_levers(study);
    let fix = match meant(key, &names) {
        Some(near) => format!("did you mean `{near}`?"),
        None if names.is_empty() => "this part has no numeric literal inputs".to_owned(),
        None => "use one of the inputs below".to_owned(),
    };
    let inputs = if names.is_empty() {
        String::new()
    } else {
        available_inputs(&names)
    };
    Err(format!(
        "unknown parameter `{key}` for solve\n    fix: {fix}\n{inputs}    syntax: `--solve \"param=lo..hi[:step]\"`\n"
    ))
}

fn spec_error_with_hints(file: &str, rules: &[String], part: Option<&str>, err: String) -> String {
    let Ok(project) = LoadedProject::load(Path::new(file), rules, &FsStore) else {
        return err;
    };
    let Ok(library) = project.library(file) else {
        return err;
    };
    let Ok(found) = study(&library, part) else {
        return err;
    };
    let names = number_levers(&found);
    if names.is_empty() {
        err
    } else {
        format!("{err}{}", available_inputs(&names))
    }
}

pub(crate) fn run(
    file: &str,
    rules: &[String],
    part: Option<&str>,
    spec_text: &str,
    params: Option<&str>,
    mode: Mode,
) -> Result<(String, bool), Broken> {
    let spec = match parse_spec(spec_text) {
        Ok(spec) => spec,
        Err(err) => return Err(Broken::Plain(spec_error_with_hints(file, rules, part, err))),
    };
    let project = LoadedProject::load(Path::new(file), rules, &FsStore)?;
    let library = project.library(file)?;
    let compiled_rules = project.compiled_rules();
    let base_swaps = match params {
        Some(source) => load_params(&library, part, source).map_err(Broken::Plain)?,
        None => Vec::new(),
    };
    let param_name = spec.param().to_owned();
    let study_res = study(&library, part);
    let found = study_res.as_ref().ok();
    let resolved = found.map(|s| resolve_solve_spot(s, &param_name));
    let numeric = resolved.as_ref().and_then(|res| res.as_ref().ok().copied());
    let (rows, unit) = match (&spec, numeric) {
        (
            SolveSpec::Range {
                param,
                start,
                end,
                step,
            },
            Some((spot, dims)),
        ) => {
            let fallback = start
                .unit
                .as_ref()
                .or(end.unit.as_ref())
                .or(step.as_ref().and_then(|s| s.unit.as_ref()));
            let lo = resolve_term(start, fallback, param, dims)?;
            let hi = resolve_term(end, fallback, param, dims)?;
            let step_val = step
                .as_ref()
                .map(|t| resolve_term(t, fallback, param, dims))
                .transpose()?;
            let values = sample_range(lo, hi, step_val)?;
            let unit = fallback
                .cloned()
                .or_else(|| found.and_then(|s| display_unit(s, spot)));
            let rows = run_numeric(
                &library,
                part,
                &base_swaps,
                spot,
                unit.as_ref(),
                &values,
                &compiled_rules,
            )?;
            (rows, unit)
        }
        (SolveSpec::Range { param, .. }, None) => {
            let why = match resolved {
                Some(Err(err)) => err,
                _ => study_res.err().unwrap_or_else(|| {
                    format!(
                        "`{param}` is not a numeric input for range solve\n    syntax: `--solve \"param=lo..hi[:step]\"`\n"
                    )
                }),
            };
            return Err(Broken::Plain(why));
        }
        (SolveSpec::List { param, items }, Some((spot, dims))) => {
            let parsed_terms: Option<Vec<RawTerm>> =
                items.iter().map(|item| parse_term(item).ok()).collect();
            if let Some(terms) = parsed_terms {
                let fallback = terms.iter().find_map(|term| term.unit.as_ref());
                let mut values = Vec::with_capacity(terms.len());
                for term in &terms {
                    values.push(resolve_term(term, fallback, param, dims)?);
                }
                let unit = fallback
                    .cloned()
                    .or_else(|| found.and_then(|s| display_unit(s, spot)));
                let rows = run_numeric(
                    &library,
                    part,
                    &base_swaps,
                    spot,
                    unit.as_ref(),
                    &values,
                    &compiled_rules,
                )?;
                (rows, unit)
            } else {
                let rows = run_text(
                    file,
                    &library,
                    part,
                    &base_swaps,
                    param,
                    items,
                    &compiled_rules,
                )?;
                (rows, None)
            }
        }
        (SolveSpec::List { param, items }, None) => {
            let rows = run_text(
                file,
                &library,
                part,
                &base_swaps,
                param,
                items,
                &compiled_rules,
            )?;
            (rows, None)
        }
    };
    let report = build_report(param_name, rows, unit.as_ref());
    let text = if mode == Mode::Json {
        serde_json::to_string_pretty(&report)
            .map(|body| format!("{body}\n"))
            .map_err(|err| Broken::Plain(format!("{err}\n")))?
    } else {
        format_text(&report)
    };
    Ok((text, report.pass))
}
