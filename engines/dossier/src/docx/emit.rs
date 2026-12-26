use super::omml;
use super::{Math, Paper, Piece, RED, Run};

const fn xml_table() -> [bool; 256] {
    let mut t = [false; 256];
    t[38] = true;
    t[60] = true;
    t[62] = true;
    t[34] = true;
    t
}

const XML_SPECIAL: [bool; 256] = xml_table();

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RunMode {
    Normal,
    BoldHead,
}

pub(super) fn write_esc(out: &mut String, text: &str) {
    let bytes = text.as_bytes();
    out.reserve(bytes.len());
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(&b) = bytes.get(i) else {
            break;
        };
        if !XML_SPECIAL.get(usize::from(b)).copied().unwrap_or(false) {
            i += 1;
            continue;
        }
        if i > start
            && let Some(head) = text.get(start..i)
        {
            out.push_str(head);
        }
        match b {
            b'&' => out.push_str("&amp;"),
            b'<' => out.push_str("&lt;"),
            b'>' => out.push_str("&gt;"),
            _ => out.push_str("&quot;"),
        }
        i += 1;
        start = i;
    }
    if start < bytes.len()
        && let Some(tail) = text.get(start..)
    {
        out.push_str(tail);
    }
}

pub(super) fn push_usize(out: &mut String, mut value: usize) {
    let mut buf = [0u8; 20];
    let mut len = 0usize;
    for slot in buf.iter_mut().rev() {
        *slot = b'0' + u8::try_from(value % 10).unwrap_or(0);
        value /= 10;
        len += 1;
        if value == 0 {
            break;
        }
    }
    if let Some(tail) = buf.get(20 - len..)
        && let Ok(text) = std::str::from_utf8(tail)
    {
        out.push_str(text);
    }
}

pub(super) fn write_text(out: &mut String, text: &str, look: &str, mode: RunMode) {
    if text.is_empty() {
        return;
    }
    out.push_str("<w:r>");
    let need_bold = mode == RunMode::BoldHead && !look.contains("<w:b/>");
    if need_bold || !look.is_empty() {
        out.push_str("<w:rPr>");
        if need_bold {
            out.push_str("<w:b/>");
        }
        out.push_str(look);
        out.push_str("</w:rPr>");
    }
    for (at, line) in text.split('\n').enumerate() {
        if at > 0 {
            out.push_str("<w:br/>");
        }
        out.push_str("<w:t xml:space=\"preserve\">");
        write_esc(out, line);
        out.push_str("</w:t>");
    }
    out.push_str("</w:r>");
}

pub(super) fn write_plain(out: &mut String, said: &str) {
    write_text(out, said, "", RunMode::Normal);
}

fn write_run(out: &mut String, paper: &Paper, one: &Run, mode: RunMode) {
    match one {
        Run::Text(said) => write_text(out, said, "", mode),
        Run::Strong(said) => write_text(out, said, "<w:b/>", mode),
        Run::Code(said) => write_text(out, said, "<w:rStyle w:val=\"Code\"/>", mode),
        Run::Alarm(said) => {
            out.push_str("<w:r><w:rPr><w:b/><w:color w:val=\"");
            out.push_str(RED);
            out.push_str("\"/></w:rPr>");
            for (at, line) in said.split('\n').enumerate() {
                if at > 0 {
                    out.push_str("<w:br/>");
                }
                out.push_str("<w:t xml:space=\"preserve\">");
                write_esc(out, line);
                out.push_str("</w:t>");
            }
            out.push_str("</w:r>");
        }
        Run::Value(path, said) => write_text(out, paper.value(path, said), "", mode),
        Run::Math(Math::Row(many)) if many.is_empty() => {}
        Run::Math(one) => omml::write_inline(out, one),
        Run::Cite(number) => {
            out.push_str("<w:r>");
            if mode == RunMode::BoldHead {
                out.push_str("<w:rPr><w:b/></w:rPr>");
            }
            out.push_str("<w:t xml:space=\"preserve\">[");
            push_usize(out, *number);
            out.push_str("]</w:t></w:r>");
        }
    }
}

pub(super) fn write_runs(out: &mut String, paper: &Paper, all: &[Run], mode: RunMode) {
    for one in all {
        write_run(out, paper, one, mode);
    }
}

pub(super) fn open_para(out: &mut String, style: &str, more: &str) {
    out.push_str("<w:p><w:pPr>");
    if !style.is_empty() {
        out.push_str("<w:pStyle w:val=\"");
        out.push_str(style);
        out.push_str("\"/>");
    }
    out.push_str(more);
    out.push_str("</w:pPr>");
}

pub(super) fn close_para(out: &mut String) {
    out.push_str("</w:p>\n");
}

fn front_para(out: &mut String, style: &str, more: &str, said: &str) {
    open_para(out, style, more);
    write_plain(out, said);
    close_para(out);
}

fn list(out: &mut String, title: &str, code: &str, lines: &[(u8, String)]) {
    if lines.is_empty() {
        return;
    }
    front_para(out, "ListHead", "", title);
    let last = lines.len() - 1;
    for (at, (level, said)) in lines.iter().enumerate() {
        let style = if *level == 1 { "TOC1" } else { "TOC2" };
        open_para(out, style, "");
        if at == 0 {
            out.push_str(
                "<w:r><w:fldChar w:fldCharType=\"begin\" w:dirty=\"true\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> ",
            );
            write_esc(out, code);
            out.push_str(" </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>");
        }
        write_plain(out, said);
        if at == last {
            out.push_str("<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
        }
        close_para(out);
    }
}

pub(super) fn front(out: &mut String, paper: &Paper) {
    let title = &paper.title;
    if !paper.cover() {
        let label = paper.word(paper.layout.label_key()).to_uppercase();
        front_para(out, "Front", "", &label);
        front_para(out, "Title", "", &title.name);
        if !title.about.is_empty() {
            front_para(out, "Front", "", &title.about);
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
                open_para(out, "Front", "");
                out.push_str("<w:r><w:t xml:space=\"preserve\">");
                any = true;
            } else {
                write_esc(out, " · ");
            }
            write_esc(out, field);
        }
        if any {
            out.push_str("</w:t></w:r>");
            close_para(out);
        }
        return;
    }
    let gap = "<w:spacing w:before=\"1800\"/>";
    if !title.organisation.is_empty() {
        front_para(out, "Front", gap, &title.organisation.to_uppercase());
    }
    if !title.department.is_empty() {
        let more = if title.organisation.is_empty() {
            gap
        } else {
            ""
        };
        front_para(out, "Front", more, &title.department);
    }
    front_para(out, "Front", gap, paper.word("report"));
    front_para(out, "Title", "", &title.name);
    if !title.about.is_empty() {
        front_para(out, "Front", "", &title.about);
    }
    let facts = [&title.project, &title.number, &title.revision];
    for (at, one) in facts.into_iter().filter(|one| !one.is_empty()).enumerate() {
        let more = if at == 0 { gap } else { "" };
        front_para(out, "Front", more, one);
    }
    for (role, name) in &title.people {
        open_para(out, "Front", "");
        out.push_str("<w:r><w:t xml:space=\"preserve\">");
        write_esc(out, role);
        out.push_str(": ");
        write_esc(out, name);
        out.push_str("</w:t></w:r>");
        close_para(out);
    }
    if !title.date.is_empty() {
        front_para(out, "Front", "", &title.date);
    }
    out.push_str("<w:p><w:pPr><w:pageBreakBefore/></w:pPr></w:p>\n");
    let (mut heads, mut tables, mut figures) = (Vec::new(), Vec::new(), Vec::new());
    for one in &paper.pieces {
        match one {
            Piece::Part(said) => heads.push((1, said.clone())),
            Piece::Chapter(number, said) => {
                heads.push((1, format!("{} {number}. {said}", paper.word("chapter"))));
            }
            Piece::Section(number, said) => heads.push((2, format!("{number} {said}"))),
            Piece::Table(one) if !one.number.is_empty() && !one.title.is_empty() => {
                tables.push((
                    1,
                    format!("{} {}. {}", paper.word("table"), one.number, one.title),
                ));
            }
            Piece::Figure { number, title, .. } if !number.is_empty() => {
                figures.push((1, format!("{} {number}. {title}", paper.word("figure"))));
            }
            _ => {}
        }
    }
    list(
        out,
        paper.word("contents"),
        "TOC \\o \"1-2\" \\h \\z",
        &heads,
    );
    list(
        out,
        paper.word("tables"),
        "TOC \\h \\z \\t \"Table Caption,1\"",
        &tables,
    );
    list(
        out,
        paper.word("figures"),
        "TOC \\h \\z \\t \"Figure Caption,1\"",
        &figures,
    );
}
