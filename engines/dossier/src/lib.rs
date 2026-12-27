use arc_design::{Answer, Design, Fault, Node, Value};
use arc_solid::Body;

mod assembly_guide;
mod audit;
mod book;
mod built;
mod chapter;
mod docx;
pub mod drawing;
mod eased;
mod ends;
pub mod figure;
mod front;
mod graph;
mod head;
mod job;
mod judge;
mod layout;
mod like;
mod list;
mod look;
mod math;
mod page;
pub mod piece;
mod profile;
mod proof;
mod reach;
pub mod rule;
mod sign;
mod speech;
mod strange;
mod sum;
#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
mod tex;
mod topic;
mod trail;
mod train;
mod trim;
mod typ;

pub use assembly_guide::{
    AssemblyBooklet, AssemblyStep, AssemblyStepInput, StepOrder, build_assembly_booklet,
};
pub use audit::{
    AuditFinding, AuditReport, AuditRule, INVARIANT_COUNT, audit_paper, audit_rendered, audit_text,
};
use book::Book;
use front::Verdicts;
use graph::Graph;
use head::Heads;
pub use layout::{LayoutError, ReportLayout, ReportMeta};
pub use look::{HINT, WORDS};
use page::Page;
use piece::{Paper, Piece};
pub use proof::{
    BomChange, BomChangeKind, BomLine, CheckBinding, CheckChange, CheckOutcome, EcoReport,
    EqualityMismatch, EqualityReport, FactOrigin, FactRecord, FormulaClaim, NeedTrace, ParamChange,
    ParamValue, ProvenanceIssue, ProvenanceIssueKind, ProvenanceLedger, RevisionSnapshot, SpecNeed,
    TraceabilityReport, build_eco, build_provenance_ledger, prove_dossier_equality,
    prove_spec_traceability, render_eco_markdown, render_eco_typst,
};
use speech::Speech;

pub const NOTE: &str = "the dossier, a design report; `typst compile FILE.typ` makes the PDF, `--input show=short` leaves out the worked steps";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Typ,
    Tex,
    Docx,
}

#[derive(Debug)]
pub struct Study {
    pub name: &'static str,
    pub result: Result<Answer, Fault>,
}

#[derive(Debug)]
pub struct Sheets {
    pub made: Vec<(String, Option<String>)>,
    pub bought: Vec<String>,
}

#[derive(Debug)]
pub struct Open {
    pub name: String,
    pub why: String,
}

#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    pub file: &'a str,
    pub design: &'a Design,
    pub bodies: &'a [Body],
    pub sheets: &'a Sheets,
    pub studies: &'a [Study],
    pub open: &'a [Open],
    pub faults: &'a [Fault],
    pub views: &'a [figure::View],
}

const SAID: [(&str, &str); 11] = [
    ("contents", "Contents"),
    ("tables", "List of tables"),
    ("figures", "List of figures"),
    ("table", "Table"),
    ("figure", "Figure"),
    ("chapter", "Chapter"),
    ("known", "where"),
    ("margin", "Margin"),
    ("report", "Design report"),
    ("brief", "Executive engineering brief"),
    ("compliance", "Verification & audit pack"),
];

fn values(root: &Node, speech: Speech) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for node in std::iter::once(root).chain(&root.nodes) {
        let facts = node.facts.iter().filter(|fact| !fact.hidden);
        for fact in facts.filter(|fact| matches!(fact.value, Value::Number(_))) {
            let path = format!("{}.{}", node.path, fact.name);
            let path = path.strip_prefix(&format!("{}.", root.name));
            let path = path.unwrap_or_default().to_owned();
            out.push((path, speech.shown(&fact.value)));
        }
    }
    out
}

#[must_use]
pub fn unsaid(root: &Node, of: &str, say: &str) -> bool {
    let speech = Speech::of(root);
    let say = say.split(';').next().unwrap_or(say);
    let say = if say.contains(' ') {
        say.to_owned()
    } else {
        speech::plain(say)
    };
    let own = speech.known(&format!("{of}: {say}"));
    speech.foreign && own.or_else(|| speech.known(&say)).is_none()
}

fn clean_path(page: &Page<'_, '_>, raw: &str) -> String {
    if let Some(title) = page.titles.get(raw) {
        return title.clone();
    }
    if let Some(node) = page.graph.node(raw) {
        return page.speech.title(node);
    }
    if let Some((home, fact)) = raw.rsplit_once('.')
        && let Some(node) = page.graph.node(home)
        && let Some(value) = node.fact(fact)
    {
        return page.speech.label(node, fact, value);
    }
    page.speech.path(raw)
}

#[must_use]
pub fn paper(inputs: &Inputs<'_>) -> Paper {
    let Inputs { file, design, .. } = *inputs;
    let root = &design.root;
    let speech = Speech::of(root);
    let graph = Graph::new(design);
    let rows = judge::rows(design, &graph, speech);
    let heads = Heads::of(root, &graph, &rows);
    let mut open = topic::open(&heads.all);
    open.splice(
        0..0,
        inputs.open.iter().map(|one| Open {
            name: one.name.clone(),
            why: one.why.clone(),
        }),
    );
    let inputs = &Inputs {
        open: &open,
        ..*inputs
    };
    let page = Page {
        design,
        graph: &graph,
        speech,
        rows: &rows,
        titles: page::titles(root, &heads, speech),
        heads: &heads,
    };
    let job = job::job(file, root, speech);
    let name = job.title.clone().unwrap_or_else(|| speech.title(root));
    let meta = ReportMeta::from_root(root).unwrap_or_default();
    let title = front::title(root, speech, name, &meta);
    let verdicts = Verdicts::of(&page, inputs);
    let mut book = Book::new(&page);
    match meta.layout {
        ReportLayout::Brief => {
            book.flat = true;
            profile::brief(&mut book, &verdicts, inputs, job.before);
        }
        ReportLayout::Compliance => {
            book.flat = true;
            profile::compliance(&mut book, &verdicts, inputs, job.before, &title);
        }
        ReportLayout::Technical => {
            front::overview(&mut book, &verdicts);
            train::table(&mut book);
            front::brief(&mut book, job.before);
            let mut loops = heads.loops.clone();
            let leads = heads.all.iter().any(|head| topic::leads(head.node));
            let (plain, topical): (Vec<&head::Head<'_>>, Vec<_>) =
                heads.all.iter().partition(|head| {
                    let whole = leads && !head.node.path.contains('.');
                    topic::topic(head.node).is_none() && !whole
                });
            for head in plain {
                loops.extend(chapter::chapter(
                    &mut book,
                    head,
                    inputs,
                    chapter::Level::Chapter,
                ));
            }
            loops.extend(topic::chapters(&mut book, &topical, inputs));
            front::closing(&mut book, inputs);
            for (from, to) in loops {
                let from = clean_path(&page, &from);
                let to = clean_path(&page, &to);
                let text = speech.fill(
                    "{} and {} need each other, so no order shows one before the other.",
                    &[&from, &to],
                );
                book.add(Piece::Gap(text));
            }
            job.after.into_iter().for_each(|piece| book.add(piece));
            front::conclusion(&mut book, &verdicts);
        }
    }
    if !book.docs.is_empty() {
        book.part("References");
        let docs = std::mem::take(&mut book.docs);
        book.add(Piece::Sources(docs));
    }
    let language = if speech.foreign { "vi" } else { "en" };
    Paper {
        layout: meta.layout,
        title,
        language: language.to_owned(),
        words: SAID.map(|(key, text)| (key, speech.say(text))).to_vec(),
        values: values(root, speech),
        pieces: book.pieces,
    }
}

pub use eased::easier;
pub use strange::strange;

#[expect(clippy::missing_errors_doc, reason = "the fault says what is wrong")]
pub fn dossier(inputs: &Inputs<'_>, format: Format) -> Result<Vec<u8>, Fault> {
    look::check_words(&inputs.design.root)?;
    let _meta = ReportMeta::from_root(&inputs.design.root)?;
    let paper = paper(inputs);
    match format {
        Format::Typ => {
            let look = look::look(inputs.file, &inputs.design.root)?;
            Ok(typ::write(&paper, look.as_deref()).into_bytes())
        }
        Format::Tex => Ok(tex::write(&paper).into_bytes()),
        Format::Docx => docx::write(&paper).map_err(|err| Fault {
            path: inputs.file.to_owned(),
            message: format!("the Word file cannot be packed: {err}"),
            fix: "write it to another place, or render `--dossier typ`".to_owned(),
        }),
    }
}
