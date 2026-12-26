use std::fmt::Write as _;

use arc_syntax::Lines as _;

use super::drawing::{Drawing, Pen, Side};
use super::piece::{Cell, Check, Choice, Math, Paper, Piece, Role, Run, Step, Table, broken};

mod escape;

use escape::{FracStyle, push_usize, write_math, write_said};

const LOOK: &str = include_str!("look.tex");
const POINT: f64 = 72.27 / 25.4;
const TEXT_WIDE: f64 = 166.0;

#[cfg(test)]
use self::escape::said;

#[cfg(test)]
fn mark(ch: char) -> String {
    let mut out = String::new();
    escape::write_mark(&mut out, ch);
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Listed {
    Tables,
    Figures,
}

fn write_run(out: &mut String, paper: &Paper, one: &Run) {
    match one {
        Run::Text(text) => write_said(out, text),
        Run::Strong(text) => {
            out.push_str("\\textbf{");
            write_said(out, text);
            out.push('}');
        }
        Run::Code(text) => {
            out.push_str("\\texttt{");
            write_said(out, text);
            out.push('}');
        }
        Run::Alarm(text) => {
            out.push_str("\\alarm{");
            write_said(out, text);
            out.push('}');
        }
        Run::Value(path, text) => write_said(out, paper.value(path, text)),
        Run::Math(Math::Row(many)) if many.is_empty() => {}
        Run::Math(one) => {
            out.push_str("\\(");
            write_math(out, one, FracStyle::Display);
            out.push_str("\\)");
        }
        Run::Cite(number) => {
            out.push('[');
            push_usize(out, *number);
            out.push(']');
        }
    }
}

fn write_runs(out: &mut String, paper: &Paper, all: &[Run]) {
    for one in all {
        write_run(out, paper, one);
    }
}

fn write_row(out: &mut String, paper: &Paper, cells: &[Cell]) {
    for (at, cell) in cells.iter().enumerate() {
        if at > 0 {
            out.push_str(" & ");
        }
        write_runs(out, paper, cell);
    }
}

fn table(paper: &Paper, one: &Table, out: &mut String) {
    if !one.title.is_empty() {
        if one.number.is_empty() {
            out.push_str("\\par\\noindent ");
            write_said(out, &one.title);
            out.push_str("\\par\n");
        } else {
            out.push_str("\\dossiertable{");
            write_said(out, &one.number);
            out.push_str("}{");
            write_said(out, &one.title);
            out.push_str("}\n");
        }
    }
    let sum: u32 = one.wide.iter().copied().map(u32::from).sum::<u32>().max(1);
    let size = if one.role == Role::Plain && one.title.is_empty() {
        "\\small"
    } else {
        "\\footnotesize"
    };
    out.push('{');
    out.push_str(size);
    out.push_str("\\begin{longtable}{");
    for (at, wide) in one.wide.iter().enumerate() {
        let align = if at == 0 {
            "\\raggedright"
        } else {
            "\\centering"
        };
        let part = f64::from(*wide) / f64::from(sum);
        out.add(format_args!(
            ">{{{align}\\arraybackslash}}p{{\\dimexpr{part:.4}\\linewidth-2\\tabcolsep-1.2\\arrayrulewidth\\relax}}"
        ));
    }
    out.push_str("}\n\\hline\\rowcolor[gray]{0.95} ");
    for (at, cell) in one.heads.iter().enumerate() {
        if at > 0 {
            out.push_str(" & ");
        }
        out.push_str("\\textbf{");
        write_runs(out, paper, cell);
        out.push('}');
    }
    out.push_str(" \\\\ \\hline\\endhead\n");
    for (at, cells) in one.rows.iter().enumerate() {
        write_row(out, paper, cells);
        if one.held(at) {
            out.push_str(" \\\\* \\hline\n");
        } else {
            out.push_str(" \\\\ \\hline\n");
        }
    }
    out.push_str("\\end{longtable}}\n");
}

fn equation(sign: Option<&Math>, lines: &[Math], out: &mut String) {
    let Some((first, rest)) = lines.split_first() else {
        return;
    };
    let long = broken(sign, lines);
    out.push_str("\\begin{equation*}\n");
    if long {
        out.push_str("\\begin{split}\n");
    }
    if let Some(sign) = sign {
        write_math(out, sign, FracStyle::Display);
        out.push_str(if long { " &= " } else { " = " });
    } else if long {
        out.push_str("& ");
    }
    write_math(out, first, FracStyle::Display);
    if long {
        out.push('\n');
        for line in rest {
            out.push_str("\\\\ &= ");
            write_math(out, line, FracStyle::Display);
            out.push('\n');
        }
        out.push_str("\\end{split}\n");
    } else {
        for line in rest {
            out.push_str(" = ");
            write_math(out, line, FracStyle::Display);
        }
        out.push('\n');
    }
    out.push_str("\\end{equation*}\n");
}

fn step(paper: &Paper, one: &Step, out: &mut String) {
    if !one.title.is_empty() || !one.why.is_empty() {
        out.push_str("\\dossierstep{");
        if !one.title.is_empty() {
            out.push_str("\\textbf{");
            write_said(out, &one.title);
            out.push('}');
        }
        if !one.why.is_empty() {
            out.push_str(": ");
            write_said(out, &one.why);
        }
        out.push_str("}\n");
    }
    equation(one.sign.as_ref(), &one.lines, out);
    if !one.known.is_empty() {
        out.push_str("\\dossierknown{");
        write_said(out, paper.word("known"));
        out.push(' ');
        for (at, (sign, text)) in one.known.iter().enumerate() {
            if at > 0 {
                out.push_str("; ");
            }
            out.push_str("\\(");
            write_math(out, sign, FracStyle::Display);
            out.push_str("\\): ");
            write_said(out, text);
        }
        out.push_str(".}\n");
    }
}

fn write_side(out: &mut String, one: &Math) {
    if matches!(one, Math::Row(many) if many.is_empty()) {
        return;
    }
    out.push_str("\\(");
    write_math(out, one, FracStyle::Display);
    out.push_str("\\)");
}

fn check(paper: &Paper, one: &Check, out: &mut String) {
    let (edge, back) = if one.pass {
        ("black!45", "white")
    } else {
        ("alarmred", "alarmred!6")
    };
    out.push_str("\\begin{dossiercheck}{");
    out.push_str(edge);
    out.push_str("}{");
    out.push_str(back);
    out.push_str("}\n");
    write_said(out, &one.say);
    out.push_str("\\\\\n");
    write_side(out, &one.left);
    out.push(' ');
    write_side(out, &one.right);
    out.push_str(" \\hfill ");
    if one.margin != "\u{2013}" {
        out.push_str("{\\small ");
        write_said(out, paper.word("margin"));
        out.push_str(": ");
        write_said(out, &one.margin);
        out.push_str("}\\hspace{0.8em}");
    }
    out.push_str(if one.pass { "\\textbf{" } else { "\\alarm{" });
    write_said(out, &one.verdict);
    out.push_str("}\n\\end{dossiercheck}\n");
}

fn choice(paper: &Paper, one: &Choice, out: &mut String) {
    out.push_str("\\emph{");
    write_said(out, &one.title);
    out.push_str("}: ");
    let before = out.len();
    write_runs(out, paper, &one.by);
    let wrote_by = out.len() > before;
    if !one.rows.is_empty() {
        if wrote_by {
            out.push_str(": ");
        }
        for (at, (sign, label, value)) in one.rows.iter().enumerate() {
            if at > 0 {
                out.push_str("; ");
            }
            write_said(out, label);
            out.push(' ');
            let empty_sign = matches!(sign, Math::Row(many) if many.is_empty());
            if !empty_sign {
                out.push_str("\\(");
                write_math(out, sign, FracStyle::Display);
                out.push_str("\\) = ");
            }
            write_said(out, value);
        }
    }
    out.push_str("\\par\n");
}

fn figure(number: &str, title: &str, drawing: &Drawing, out: &mut String) {
    let wide = drawing.wide.min(TEXT_WIDE);
    out.line(format_args!(
        "\\par{{\\centering\\begin{{adjustbox}}{{max width={wide:.1}mm}}\\begin{{tikzpicture}}[x=1mm,y=-1mm]"
    ));
    out.line(format_args!(
        "\\useasboundingbox (0,0) rectangle ({:.2},{:.2});",
        drawing.wide, drawing.high
    ));
    let mut last = None;
    for (a, b, pen) in &drawing.lines {
        if last != Some((*a, *pen)) {
            if last.is_some() {
                out.push_str(";\n");
            }
            let style = match pen {
                Pen::Bold => "b",
                Pen::Thin => "t",
                Pen::Axis => "c",
                Pen::Hatch => "h",
            };
            out.add(format_args!("\\draw[{style}] ({:.3},{:.3})", a.x, a.y));
        }
        out.add(format_args!(" -- ({:.3},{:.3})", b.x, b.y));
        last = Some((*b, *pen));
    }
    if last.is_some() {
        out.push_str(";\n");
    }
    for [a, b, c] in &drawing.tips {
        out.line(format_args!(
            "\\fill ({:.3},{:.3}) -- ({:.3},{:.3}) -- ({:.3},{:.3}) -- cycle;",
            a.x, a.y, b.x, b.y, c.x, c.y
        ));
    }
    for label in &drawing.labels {
        let anchor = match label.side {
            Side::Left | Side::Up => "base west",
            Side::Middle => "base",
            Side::Right => "base east",
        };
        let turn = if label.side == Side::Up {
            ",rotate=90"
        } else {
            ""
        };
        let fill = if label.clear { "" } else { ",fill=white" };
        let size = label.size * POINT;
        let done = write!(
            out,
            "\\node[anchor={anchor},inner sep=0{turn}{fill},font=\\fontsize{{{size:.2}pt}}{{{:.2}pt}}\\selectfont\\sffamily] at ({:.3},{:.3}) {{",
            size * 1.2,
            label.at.x,
            label.at.y
        );
        debug_assert!(done.is_ok());
        write_said(out, &label.text);
        out.push_str("};\n");
    }
    out.push_str("\\end{tikzpicture}\\end{adjustbox}\\par}\n");
    if number.is_empty() {
        out.push_str("\\par{\\centering ");
        write_said(out, title);
        out.push_str("\\par}\n");
    } else {
        out.push_str("\\dossierfigure{");
        write_said(out, number);
        out.push_str("}{");
        write_said(out, title);
        out.push_str("}\n");
    }
}

fn piece(paper: &Paper, one: &Piece, out: &mut String) {
    match one {
        Piece::Part(title) => {
            out.push_str("\n\\dossierpart{");
            write_said(out, title);
            out.push_str("}\n");
        }
        Piece::Chapter(number, title) => {
            out.push_str("\n\\dossierchapter{");
            write_said(out, number);
            out.push_str("}{");
            write_said(out, title);
            out.push_str("}\n");
        }
        Piece::Section(number, title) => {
            out.push_str("\n\\dossiersection{");
            write_said(out, number);
            out.push_str("}{");
            write_said(out, title);
            out.push_str("}\n");
        }
        Piece::Text(text) => {
            write_runs(out, paper, text);
            out.push_str("\\par\n");
        }
        Piece::Points(points) => {
            out.push_str("\\begin{itemize}\n");
            for point in points {
                out.push_str("\\item ");
                write_runs(out, paper, point);
                out.push('\n');
            }
            out.push_str("\\end{itemize}\n");
        }
        Piece::Table(one) => table(paper, one, out),
        Piece::Step(one) => step(paper, one, out),
        Piece::Check(one) => check(paper, one, out),
        Piece::Choice(one) => choice(paper, one, out),
        Piece::Figure {
            number,
            title,
            drawing,
        } => figure(number, title, drawing, out),
        Piece::Gap(text) => {
            out.push_str("\\begin{dossiergap}");
            write_said(out, text);
            out.push_str("\\end{dossiergap}\n");
        }
        Piece::Sources(all) => {
            for (at, one) in all.iter().enumerate() {
                out.push('[');
                push_usize(out, at + 1);
                out.push_str("] ");
                write_said(out, one);
                out.push_str("\\par\n");
            }
        }
    }
}

fn front_inline(paper: &Paper, out: &mut String) {
    let title = &paper.title;
    out.push_str("\\noindent\\rule{\\linewidth}{0.8pt}\\par\\vspace{0.3em}\n");
    out.push_str("{\\centering{\\footnotesize\\color{faint}\\MakeUppercase{");
    write_said(out, paper.word(paper.layout.label_key()));
    out.push_str("}}\\par{\\Large\\textbf{");
    write_said(out, &title.name);
    out.push_str("}}\\par}\n");
    if !title.about.is_empty() {
        out.push_str("{\\centering ");
        write_said(out, &title.about);
        out.push_str("\\par}\n");
    }
    let fields = [
        title.organisation.as_str(),
        title.department.as_str(),
        title.number.as_str(),
        title.revision.as_str(),
        title.date.as_str(),
    ];
    let mut any = false;
    for field in fields {
        if field.is_empty() {
            continue;
        }
        if !any {
            out.push_str("{\\centering{\\footnotesize\\color{faint}");
            any = true;
        } else {
            write_said(out, " · ");
        }
        write_said(out, field);
    }
    if any {
        out.push_str("}\\par}\n");
    }
    out.push_str("\\vspace{0.2em}\\noindent\\rule{\\linewidth}{0.8pt}\\par\\vspace{0.5em}\n");
}

fn front(paper: &Paper, out: &mut String) {
    if !paper.cover() {
        front_inline(paper, out);
        return;
    }
    let title = &paper.title;
    out.push_str("\\begin{titlepage}\\centering\\vspace*{\\fill}\n");
    if !title.organisation.is_empty() {
        out.push_str("{\\large\\MakeUppercase{");
        write_said(out, &title.organisation);
        out.push_str("}}\\par\n");
    }
    if !title.department.is_empty() {
        out.push_str("{\\normalsize\\color{faint}");
        write_said(out, &title.department);
        out.push_str("}\\par\n");
    }
    if !title.organisation.is_empty() || !title.department.is_empty() {
        out.push_str("\\vspace*{\\fill}\n");
    }
    out.push_str("{\\large ");
    write_said(out, paper.word("report"));
    out.push_str("}\\par\\vspace{0.6em}\n{\\fontsize{22pt}{26pt}\\selectfont\\textbf{");
    write_said(out, &title.name);
    out.push_str("}}\\par\n");
    if !title.about.is_empty() {
        out.push_str("\\vspace{0.8em}{\\large ");
        write_said(out, &title.about);
        out.push_str("}\\par\n");
    }
    out.push_str("\\vspace*{\\fill}\n");
    for one in [&title.project, &title.number, &title.revision] {
        if !one.is_empty() {
            write_said(out, one);
            out.push_str("\\par\n");
        }
    }
    if !title.people.is_empty() {
        out.push_str("\\vspace{1em}\\begin{tabular}{ll}\n");
        for (role, name) in &title.people {
            write_said(out, role);
            out.push_str(" & ");
            write_said(out, name);
            out.push_str(" \\\\\n");
        }
        out.push_str("\\end{tabular}\\par\n");
    }
    if !title.date.is_empty() {
        write_said(out, &title.date);
        out.push_str("\\par\n");
    }
    out.push_str("\\vspace*{\\fill}\\end{titlepage}\n\\tableofcontents\n");
    let has = |kind: Listed| {
        paper.pieces.iter().any(|one| match one {
            Piece::Table(one) => {
                kind == Listed::Tables && !one.number.is_empty() && !one.title.is_empty()
            }
            Piece::Figure { number, .. } => kind == Listed::Figures && !number.is_empty(),
            _ => false,
        })
    };
    if has(Listed::Tables) {
        out.push_str("\\listoftables\n");
    }
    if has(Listed::Figures) {
        out.push_str("\\listoffigures\n");
    }
    out.push_str("\\clearpage\n");
}

fn write_hypersetup(out: &mut String, paper: &Paper) {
    let t = &paper.title;
    out.push_str("\\hypersetup{pdftitle={");
    write_said(out, &t.name);
    out.push('}');
    let who = t
        .people
        .iter()
        .map(|(_, p)| p.trim())
        .find(|p| !p.is_empty())
        .unwrap_or(t.organisation.trim());
    if !who.is_empty() {
        out.push_str(",pdfauthor={");
        write_said(out, who);
        out.push('}');
    }
    let about = t.about.trim();
    if !about.is_empty() {
        out.push_str(",pdfsubject={");
        write_said(out, about);
        out.push('}');
    }
    let mut has_kw = false;
    for kw in [t.project.trim(), t.number.trim(), t.revision.trim()] {
        if kw.is_empty() {
            continue;
        }
        if !has_kw {
            out.push_str(",pdfkeywords={");
            has_kw = true;
        } else {
            out.push_str(", ");
        }
        write_said(out, kw);
    }
    if has_kw {
        out.push('}');
    }
    out.push_str("}\n\\begin{document}\n");
}

pub(super) fn write(paper: &Paper) -> String {
    let mut out = String::with_capacity(LOOK.len() + paper.pieces.len().saturating_mul(256) + 512);
    out.push_str("\\documentclass[11pt,a4paper]{article}\n");
    out.push_str(LOOK);
    let words = [
        ("contentsname", "contents"),
        ("listtablename", "tables"),
        ("listfigurename", "figures"),
        ("chapterword", "chapter"),
        ("tableword", "table"),
        ("figureword", "figure"),
    ];
    for (name, key) in words {
        let command = if name.ends_with("word") {
            "\\newcommand{\\"
        } else {
            "\\renewcommand{\\"
        };
        out.push_str(command);
        out.push_str(name);
        out.push_str("}{");
        write_said(&mut out, paper.word(key));
        out.push_str("}\n");
    }
    if paper.chapters() {
        out.push_str("\\dossierpagestrue\n");
    }
    out.push_str("\\pagestyle{fancy}\\fancyhf{}\\renewcommand{\\headrulewidth}{0pt}\\fancyfoot[L]{\\footnotesize\\color{faint}");
    write_said(&mut out, &paper.title.name);
    out.push_str(
        "}\\fancyfoot[R]{\\footnotesize\\color{faint}\\thepage\\ / \\pageref{LastPage}}\n",
    );
    write_hypersetup(&mut out, paper);
    front(paper, &mut out);
    for one in &paper.pieces {
        piece(paper, one, &mut out);
    }
    out.push_str("\\end{document}\n");
    out
}

#[cfg(test)]
#[path = "tex.test.rs"]
mod tests;
