use arc_syntax::Lines as _;
use clap::Args as Group;
use rayon::prelude::*;
use serde::Serialize;

use super::{draw_existing, draw_step, is_step_file};
use crate::Outcome;
use crate::lift;
use crate::show::render::{self, Dossier, Export, Form};

#[derive(Group, Default)]
pub(in crate::cli) struct BatchArgs {
    #[arg(
        long,
        value_name = "FILE",
        num_args = 1..,
        help = "Render multiple .arcl files concurrently in parallel"
    )]
    pub(in crate::cli) batch: Vec<String>,
    #[arg(long, help = "Print a compact 1-line JSON summary")]
    pub(in crate::cli) json_summary: bool,
}

#[derive(Serialize)]
pub(super) struct BatchItem {
    pub(super) file: String,
    pub(super) ok: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) outputs: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) error: Option<String>,
}

#[derive(Serialize)]
pub(super) struct RenderSummary {
    pub(super) cmd: &'static str,
    pub(super) ok: bool,
    pub(super) total: usize,
    pub(super) succeeded: usize,
    pub(super) failed: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) items: Vec<BatchItem>,
}

pub(crate) fn json_line<T: Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string(value)
        .map(|body| format!("{body}\n"))
        .map_err(|err| format!("{err}\n"))
}

pub(super) fn parse_outputs(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| {
            !line.is_empty()
                && !line.starts_with("note:")
                && !line.starts_with("warning:")
                && !line.starts_with("next:")
        })
        .map(|line| {
            line.split_once("  ")
                .map_or_else(|| line.trim(), |(head, _)| head.trim())
                .to_owned()
        })
        .filter(|path| !path.is_empty())
        .collect()
}

pub(in crate::cli) struct BatchOrder<'a> {
    pub(in crate::cli) files: &'a [String],
    pub(in crate::cli) to: &'a [Form],
    pub(in crate::cli) pmi: bool,
    pub(in crate::cli) dossier: Option<Dossier>,
    pub(in crate::cli) part: Option<&'a str>,
    pub(in crate::cli) params: Option<&'a str>,
    pub(in crate::cli) out: Option<&'a str>,
    pub(in crate::cli) zoom: Option<&'a str>,
    pub(in crate::cli) json_summary: bool,
}

pub(in crate::cli) fn run_batch(order: BatchOrder<'_>) -> Outcome {
    let BatchOrder {
        files,
        to,
        pmi,
        dossier,
        part,
        params,
        out,
        zoom,
        json_summary,
    } = order;
    let (forms, dossiers) = render::asked(to, dossier);
    let results: Vec<BatchItem> = files
        .par_iter()
        .map(|raw| {
            let export = Export {
                forms: &forms,
                dossiers: &dossiers,
                pmi,
            };
            let outcome = if lift::drawn(raw) {
                draw_existing(raw, to.to_vec(), None, zoom, out.map(str::to_owned))
            } else if is_step_file(raw) {
                draw_step(raw, to.to_vec(), out.map(str::to_owned))
            } else {
                render::render_zoom(raw, export, part, params, out.map(str::to_owned), zoom)
            };
            match outcome {
                Ok((text, ok)) => BatchItem {
                    file: raw.clone(),
                    ok,
                    outputs: parse_outputs(&text),
                    error: None,
                },
                Err(err) => BatchItem {
                    file: raw.clone(),
                    ok: false,
                    outputs: Vec::new(),
                    error: Some(err.trim().to_owned()),
                },
            }
        })
        .collect();
    let total = results.len();
    let succeeded = results.iter().filter(|item| item.ok).count();
    let failed = total.saturating_sub(succeeded);
    let all_ok = failed == 0;
    if json_summary {
        let line = json_line(&RenderSummary {
            cmd: "render",
            ok: all_ok,
            total,
            succeeded,
            failed,
            items: results,
        })?;
        return Ok((line, all_ok));
    }
    let mut text = String::new();
    for item in &results {
        if item.ok {
            let files_str = if item.outputs.is_empty() {
                "ok".to_owned()
            } else {
                item.outputs.join(", ")
            };
            text.line(format_args!("ok   {} -> {files_str}", item.file));
        } else {
            let err = item.error.as_deref().unwrap_or("failed");
            text.line(format_args!("fail {} -> {err}", item.file));
        }
    }
    text.line(format_args!("batch: {succeeded}/{total} rendered"));
    if succeeded == 0 && total > 0 {
        return Err(text);
    }
    Ok((text, all_ok))
}
