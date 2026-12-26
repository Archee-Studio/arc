use std::fmt::Write as _;

use zip::result::ZipError;

use super::drawing::Drawing;
use super::piece::{Cell, Check, Choice, Math, Paper, Piece, Role, Run, Step, Table, broken};

mod emit;
mod omml;
mod pack;

use emit::{
    RunMode, close_para, front, open_para, push_usize, write_esc, write_plain, write_runs,
    write_text,
};

const TEXT_WIDE: u32 = 9411;
const MM: f64 = 36_000.0;
const TEXT_MM: f64 = 166.0;
const RED: &str = "B3261E";

pub(super) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    write_esc(&mut out, text);
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RowKind {
    Head,
    Body,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Break {
    Page,
    Flow,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    Free,
    KeepNext,
}

#[cfg(test)]
fn bold_runs(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len() + 32);
    let mut rest = xml;
    while let Some(at) = rest.find("<w:r>") {
        let (head, tail) = rest.split_at(at + 5);
        out.push_str(head);
        if let Some(after) = tail.strip_prefix("<w:rPr>")
            && let Some(end) = after.find("</w:rPr>")
        {
            let props = after.get(..end).unwrap_or("");
            if props.contains("<w:b/>") {
                out.push_str("<w:rPr>");
            } else {
                out.push_str("<w:rPr><w:b/>");
            }
            rest = after;
            continue;
        }
        out.push_str("<w:rPr><w:b/></w:rPr>");
        rest = tail;
    }
    out.push_str(rest);
    out
}

struct Body<'p> {
    paper: &'p Paper,
    out: String,
    figures: Vec<String>,
}

impl Body<'_> {
    fn heading(&mut self, level: u8, said: &str, fresh: Break) {
        let more = if fresh == Break::Page && self.paper.chapters() {
            "<w:pageBreakBefore/>"
        } else {
            ""
        };
        let style = if level == 1 { "Heading1" } else { "Heading2" };
        open_para(&mut self.out, style, more);
        write_plain(&mut self.out, said);
        close_para(&mut self.out);
    }

    fn table_row(&mut self, cells: &[Cell], wides: &[u32], kind: RowKind, hold: Hold, size: &str) {
        let mark = if kind == RowKind::Head {
            "<w:tr><w:trPr><w:tblHeader/><w:cantSplit/></w:trPr>"
        } else {
            "<w:tr><w:trPr><w:cantSplit/></w:trPr>"
        };
        let mode = if kind == RowKind::Head {
            RunMode::BoldHead
        } else {
            RunMode::Normal
        };
        self.out.push_str(mark);
        for (at, (cell, wide)) in cells.iter().zip(wides).enumerate() {
            self.out.push_str("<w:tc><w:tcPr><w:tcW w:w=\"");
            push_usize(&mut self.out, usize::try_from(*wide).unwrap_or(0));
            self.out.push_str("\" w:type=\"dxa\"/>");
            if kind == RowKind::Head {
                self.out
                    .push_str("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F2F2F2\"/>");
            }
            self.out
                .push_str("</w:tcPr><w:p><w:pPr><w:pStyle w:val=\"Cell\"/>");
            if hold == Hold::KeepNext {
                self.out.push_str("<w:keepNext/>");
            }
            let align = if at == 0 { "left" } else { "center" };
            self.out.push_str("<w:jc w:val=\"");
            self.out.push_str(align);
            self.out.push_str("\"/><w:rPr>");
            self.out.push_str(size);
            self.out.push_str("</w:rPr></w:pPr>");
            write_runs(&mut self.out, self.paper, cell, mode);
            self.out.push_str("</w:p></w:tc>");
        }
        self.out.push_str("</w:tr>");
    }

    fn table(&mut self, one: &Table) {
        if !one.title.is_empty() {
            open_para(&mut self.out, "TableCaption", "");
            if !one.number.is_empty() {
                self.out
                    .push_str("<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">");
                write_esc(&mut self.out, self.paper.word("table"));
                self.out.push(' ');
                write_esc(&mut self.out, &one.number);
                self.out.push_str(". </w:t></w:r>");
            }
            write_plain(&mut self.out, &one.title);
            close_para(&mut self.out);
        }
        let sum: u32 = one.wide.iter().copied().map(u32::from).sum::<u32>().max(1);
        let wides: Vec<u32> = one
            .wide
            .iter()
            .map(|wide| TEXT_WIDE * u32::from(*wide) / sum)
            .collect();
        self.out
            .push_str("<w:tbl><w:tblPr><w:tblStyle w:val=\"Grid\"/><w:tblW w:w=\"");
        push_usize(&mut self.out, usize::try_from(TEXT_WIDE).unwrap_or(0));
        self.out
            .push_str("\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>");
        for wide in &wides {
            self.out.push_str("<w:gridCol w:w=\"");
            push_usize(&mut self.out, usize::try_from(*wide).unwrap_or(0));
            self.out.push_str("\"/>");
        }
        self.out.push_str("</w:tblGrid>");
        let size = if one.role == Role::Plain && one.title.is_empty() {
            "<w:sz w:val=\"21\"/>"
        } else {
            ""
        };
        self.table_row(&one.heads, &wides, RowKind::Head, Hold::KeepNext, size);
        for (at, cells) in one.rows.iter().enumerate() {
            let hold = if one.held(at) {
                Hold::KeepNext
            } else {
                Hold::Free
            };
            self.table_row(cells, &wides, RowKind::Body, hold, size);
        }
        self.out
            .push_str("</w:tbl>\n<w:p><w:pPr><w:spacing w:after=\"0\"/></w:pPr></w:p>\n");
    }

    fn step(&mut self, one: &Step) {
        if !one.title.is_empty() || !one.why.is_empty() {
            open_para(&mut self.out, "Step", "");
            write_text(&mut self.out, &one.title, "<w:b/>", RunMode::Normal);
            if !one.why.is_empty() {
                self.out.push_str("<w:r><w:t xml:space=\"preserve\">: ");
                write_esc(&mut self.out, &one.why);
                self.out.push_str("</w:t></w:r>");
            }
            close_para(&mut self.out);
        }
        if !one.lines.is_empty() {
            let wrap = if broken(one.sign.as_ref(), &one.lines) {
                omml::Wrap::Broken
            } else {
                omml::Wrap::Inline
            };
            omml::write_display_lines(&mut self.out, one.sign.as_ref(), &one.lines, wrap);
            self.out.push('\n');
        }
        if !one.known.is_empty() {
            open_para(&mut self.out, "Known", "");
            self.out.push_str("<w:r><w:t xml:space=\"preserve\">");
            write_esc(&mut self.out, self.paper.word("known"));
            self.out.push_str(" </w:t></w:r>");
            for (at, (sign, said)) in one.known.iter().enumerate() {
                if at > 0 {
                    write_plain(&mut self.out, "; ");
                }
                omml::write_inline(&mut self.out, sign);
                self.out.push_str("<w:r><w:t xml:space=\"preserve\">: ");
                write_esc(&mut self.out, said);
                self.out.push_str("</w:t></w:r>");
            }
            write_plain(&mut self.out, ".");
            close_para(&mut self.out);
        }
    }

    fn check(&mut self, one: &Check) {
        let (edge, shade) = if one.pass {
            ("5A5A5A", "")
        } else {
            (
                RED,
                "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"FDF3F2\"/>",
            )
        };
        let done = write!(
            self.out,
            "<w:p><w:pPr><w:pStyle w:val=\"Check\"/><w:pBdr><w:left w:val=\"single\" w:sz=\"10\" w:space=\"6\" w:color=\"{edge}\"/></w:pBdr>{shade}<w:spacing w:before=\"160\"/></w:pPr>"
        );
        debug_assert!(done.is_ok());
        write_plain(&mut self.out, &one.say);
        close_para(&mut self.out);
        let done = write!(
            self.out,
            "<w:p><w:pPr><w:pStyle w:val=\"Check\"/><w:pBdr><w:left w:val=\"single\" w:sz=\"10\" w:space=\"6\" w:color=\"{edge}\"/></w:pBdr>{shade}<w:spacing w:after=\"200\"/></w:pPr>"
        );
        debug_assert!(done.is_ok());
        if !matches!(&one.left, Math::Row(many) if many.is_empty()) {
            omml::write_inline(&mut self.out, &one.left);
        }
        write_plain(&mut self.out, " ");
        if !matches!(&one.right, Math::Row(many) if many.is_empty()) {
            omml::write_inline(&mut self.out, &one.right);
        }
        self.out.push_str("<w:r><w:tab/></w:r>");
        if one.margin != "\u{2013}" {
            self.out
                .push_str("<w:r><w:rPr><w:sz w:val=\"19\"/></w:rPr><w:t xml:space=\"preserve\">");
            write_esc(&mut self.out, self.paper.word("margin"));
            self.out.push_str(": ");
            write_esc(&mut self.out, &one.margin);
            self.out.push_str("   </w:t></w:r>");
        }
        self.out.push_str("<w:r><w:rPr><w:b/>");
        if !one.pass {
            self.out.push_str("<w:color w:val=\"");
            self.out.push_str(RED);
            self.out.push_str("\"/>");
        }
        self.out.push_str("</w:rPr><w:t xml:space=\"preserve\">");
        write_esc(&mut self.out, &one.verdict);
        self.out.push_str("</w:t></w:r>");
        close_para(&mut self.out);
    }

    fn choice(&mut self, one: &Choice) {
        open_para(&mut self.out, "", "");
        self.out
            .push_str("<w:r><w:rPr><w:i/></w:rPr><w:t xml:space=\"preserve\">");
        write_esc(&mut self.out, &one.title);
        self.out.push_str(": </w:t></w:r>");
        let before = self.out.len();
        write_runs(&mut self.out, self.paper, &one.by, RunMode::Normal);
        let wrote_by = self.out.len() > before;
        if !one.rows.is_empty() {
            if wrote_by {
                write_plain(&mut self.out, ": ");
            }
            for (at, (sign, label, value)) in one.rows.iter().enumerate() {
                if at > 0 {
                    write_plain(&mut self.out, "; ");
                }
                self.out.push_str("<w:r><w:t xml:space=\"preserve\">");
                write_esc(&mut self.out, label);
                self.out.push_str(" </w:t></w:r>");
                let empty_sign = matches!(sign, Math::Row(many) if many.is_empty());
                if !empty_sign {
                    omml::write_inline(&mut self.out, sign);
                    self.out.push_str("<w:r><w:t xml:space=\"preserve\"> = ");
                    write_esc(&mut self.out, value);
                    self.out.push_str("</w:t></w:r>");
                } else {
                    write_plain(&mut self.out, value);
                }
            }
        }
        close_para(&mut self.out);
    }

    fn figure(&mut self, number: &str, title: &str, drawing: &Drawing) {
        self.figures.push(drawing.flat());
        let at = self.figures.len();
        let scale = (TEXT_MM / drawing.wide.max(1.0)).min(1.0);
        let wide = (drawing.wide * scale * MM).round();
        let high = (drawing.high * scale * MM).round();
        let done = writeln!(
            self.out,
            "<w:p><w:pPr><w:keepNext/><w:jc w:val=\"center\"/><w:spacing w:before=\"200\"/></w:pPr><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{wide}\" cy=\"{high}\"/><wp:docPr id=\"{at}\" name=\"Figure {at}\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{at}\" name=\"figure{at}.svg\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"rIdBlank\"><a:extLst><a:ext uri=\"{{96DAC541-7B7A-43D3-8B79-37D633B846F1}}\"><asvg:svgBlip r:embed=\"rIdFigure{at}\"/></a:ext></a:extLst></a:blip><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{wide}\" cy=\"{high}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
        );
        debug_assert!(done.is_ok());
        open_para(&mut self.out, "FigureCaption", "");
        if !number.is_empty() {
            self.out
                .push_str("<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">");
            write_esc(&mut self.out, self.paper.word("figure"));
            self.out.push(' ');
            write_esc(&mut self.out, number);
            self.out.push_str(". </w:t></w:r>");
        }
        write_plain(&mut self.out, title);
        close_para(&mut self.out);
    }

    fn piece(&mut self, one: &Piece) {
        match one {
            Piece::Part(title) => self.heading(1, title, Break::Flow),
            Piece::Chapter(number, title) => {
                let more = if self.paper.chapters() {
                    "<w:pageBreakBefore/>"
                } else {
                    ""
                };
                open_para(&mut self.out, "Heading1", more);
                self.out.push_str("<w:r><w:t xml:space=\"preserve\">");
                write_esc(&mut self.out, self.paper.word("chapter"));
                self.out.push(' ');
                write_esc(&mut self.out, number);
                self.out.push_str(". ");
                write_esc(&mut self.out, title);
                self.out.push_str("</w:t></w:r>");
                close_para(&mut self.out);
            }
            Piece::Section(number, title) => {
                open_para(&mut self.out, "Heading2", "");
                self.out.push_str("<w:r><w:t xml:space=\"preserve\">");
                write_esc(&mut self.out, number);
                self.out.push(' ');
                write_esc(&mut self.out, title);
                self.out.push_str("</w:t></w:r>");
                close_para(&mut self.out);
            }
            Piece::Text(said) => {
                open_para(&mut self.out, "", "");
                write_runs(&mut self.out, self.paper, said, RunMode::Normal);
                close_para(&mut self.out);
            }
            Piece::Points(points) => {
                for point in points {
                    open_para(
                        &mut self.out,
                        "Point",
                        "<w:tabs><w:tab w:val=\"left\" w:pos=\"567\"/></w:tabs>",
                    );
                    write_plain(&mut self.out, "\u{2022}\t");
                    write_runs(&mut self.out, self.paper, point, RunMode::Normal);
                    close_para(&mut self.out);
                }
            }
            Piece::Table(one) => self.table(one),
            Piece::Step(one) => self.step(one),
            Piece::Check(one) => self.check(one),
            Piece::Choice(one) => self.choice(one),
            Piece::Figure {
                number,
                title,
                drawing,
            } => self.figure(number, title, drawing),
            Piece::Gap(said) => {
                open_para(&mut self.out, "Gap", "");
                write_plain(&mut self.out, said);
                close_para(&mut self.out);
            }
            Piece::Sources(all) => {
                for (at, said) in all.iter().enumerate() {
                    open_para(&mut self.out, "", "");
                    self.out.push_str("<w:r><w:t xml:space=\"preserve\">[");
                    push_usize(&mut self.out, at + 1);
                    self.out.push_str("] ");
                    write_esc(&mut self.out, said);
                    self.out.push_str("</w:t></w:r>");
                    close_para(&mut self.out);
                }
            }
        }
    }
}

pub(super) fn write(paper: &Paper) -> Result<Vec<u8>, ZipError> {
    let mut body = Body {
        paper,
        out: String::with_capacity(paper.pieces.len().saturating_mul(512) + 1024),
        figures: Vec::new(),
    };
    front(&mut body.out, paper);
    for one in &paper.pieces {
        body.piece(one);
    }
    let first = if paper.cover() { "<w:titlePg/>" } else { "" };
    body.out.push_str(
        "<w:sectPr><w:footerReference w:type=\"default\" r:id=\"rIdFooter\"/><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1247\" w:right=\"1247\" w:bottom=\"1247\" w:left=\"1247\" w:header=\"709\" w:footer=\"567\" w:gutter=\"0\"/>",
    );
    body.out.push_str(first);
    body.out.push_str("</w:sectPr>\n");
    pack::pack(&pack::Pack {
        body: &body.out,
        name: &paper.title.name,
        language: &paper.language,
        figures: &body.figures,
    })
}

#[cfg(test)]
#[path = "docx.test.rs"]
mod tests;
