mod blend;
mod block;
mod call;
mod count;
mod even;
mod frame;
pub(crate) mod look;
pub(crate) mod more;
mod pair;
mod part;
mod pile;
mod place;
mod rows;
mod size;
mod turn;
mod value;
mod words;

use std::path::Path;

use acadrust::CadDocument;
use arc_cad::P2;
use serde::Serialize;

use crate::Broken;
use crate::edits::{Changes, changes_of};
use crate::ink;
use crate::label::labels;
use crate::page::{Page, spot};
use crate::plot::{Leaf, leaves};
pub(crate) use block::label as title_label;
use look::Look;
use more::More;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sure {
    Measured,
    Likely,
}

#[derive(Clone, Debug, Serialize)]
pub struct Finding {
    pub kind: &'static str,
    pub sure: Sure,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sheet: String,
    pub view: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub on: String,
    pub say: String,
    pub fix: String,
}

impl Finding {
    fn new(
        kind: &'static str,
        sure: Sure,
        look: &Look<'_>,
        at: P2,
        say: String,
        fix: String,
    ) -> Self {
        Self {
            view: look.name().to_owned(),
            ..Self::sheet(kind, sure, Some(at), say, fix)
        }
    }

    fn sheet(kind: &'static str, sure: Sure, at: Option<P2>, say: String, fix: String) -> Self {
        let round = |value: f64| (value * 100.0).round() / 100.0;
        Self {
            kind,
            sure,
            sheet: String::new(),
            view: "sheet".to_owned(),
            at: at.map(|p| [round(p.x), round(p.y)]),
            on: String::new(),
            say,
            fix,
        }
    }

    fn on(mut self, name: &str) -> Self {
        name.clone_into(&mut self.on);
        self
    }

    #[must_use]
    pub fn quote(&self) -> Option<&str> {
        self.say
            .split('"')
            .nth(1)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    }

    #[must_use]
    pub fn place(&self) -> String {
        let at = self.at.map(|[x, y]| spot(P2::new(x, y)));
        let on = if self.on.is_empty() {
            String::new()
        } else {
            format!(".{}", self.on)
        };
        let sheet = if self.sheet.is_empty() {
            String::new()
        } else {
            format!("{}: ", self.sheet)
        };
        match at {
            Some(at) => format!("{sheet}{}{on} at {at}", self.view),
            None => format!("{sheet}{}{on}", self.view),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Review {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<Changes>,
    pub findings: Vec<Finding>,
    pub checked: Vec<String>,
    pub unchecked: Vec<String>,
}

fn many(count: usize, word: &str) -> String {
    let end = if count == 1 { "" } else { "s" };
    format!("{count} {word}{end}")
}

fn lines(page: &Page, more: &More) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let words = page.drawing.words.iter().map(|word| word.text.as_str());
    let plates = more.plates.iter().map(|plate| plate.text.as_str());
    let fields = more.fields.iter().map(|field| field.1.as_str());
    for text in words.chain(plates).chain(fields) {
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
            if !out.iter().any(|own| own == line) {
                out.push(line.to_owned());
            }
        }
    }
    out
}

struct Looked {
    findings: Vec<Finding>,
    unchecked: Vec<String>,
    counts: [usize; COUNTED.len()],
}

const COUNTED: [&str; 6] = [
    "view",
    "size",
    "callout",
    "tolerance frame",
    "datum",
    "text",
];

fn looked(path: &Path, doc: &CadDocument) -> Result<Looked, Broken> {
    let page = Page::from_doc(path, doc)?;
    let more = More::from_doc(doc);
    let marked = frame::marked(&page, &more);
    let mut looks = look::looks(&page);
    for look in &mut looks {
        let framed = |text: &str| marked.frames.iter().any(|frame| frame.text == text);
        look.calls.retain(|call| !framed(&call.text));
    }
    let lines = lines(&page, &more);
    let mut findings = Vec::new();
    let mut unchecked = Vec::new();
    let sizes: usize = looks.iter().map(|look| look.sizes.len()).sum();
    let calls: usize = looks
        .iter()
        .map(|look| look.calls.iter().filter(|call| call.pointed).count())
        .sum();
    size::wrong(&looks, &mut findings);
    size::twice(&looks, &mut findings);
    size::loose(&page, &looks, &mut findings);
    call::check(&looks, &mut findings);
    pair::check(&looks, sizes, &mut findings);
    let slack: Vec<String> = findings
        .iter()
        .filter(|own| own.kind == "loose size")
        .map(|own| own.view.clone())
        .collect();
    let labels = labels(doc);
    let listed = part::listed(&labels, &lines);
    if listed {
        findings.retain(|own| own.kind != "views disagree");
        unchecked.push("the sizes and the views of single parts: this is an assembly".to_owned());
        place::overall(&looks, &lines, &slack, &mut findings);
    } else if sizes + calls == 0 {
        unchecked.push(
            "sizes: the sheet has none, so nothing says if a feature is missing one".to_owned(),
        );
    } else {
        place::check(&looks, &lines, &slack, &mut findings);
        place::single(&looks, &lines, &mut findings);
    }
    if !listed {
        pile::check(&page, &mut findings);
    }
    frame::check(&marked, &mut findings);
    let paper = block::check(&page, &looks, &more, (&lines, listed), &mut findings);
    if !paper.titled {
        unchecked.push("title block: none was recognised".to_owned());
    } else if !paper.named {
        unchecked
            .push("material, unit and general tolerance: the title block has no labels".to_owned());
    }
    words::check(&page, &more, paper.zoom, &mut findings);
    rows::check(&page, &looks, paper.zoom, &mut findings);
    let size = ink::factor(doc);
    part::check(
        (&labels, size),
        (&page, &lines),
        &mut findings,
        &mut unchecked,
    );
    if paper.zoom.is_none() {
        unchecked.push(
            "height of the text on paper: the file does not say how it is printed".to_owned(),
        );
    }
    if turn::check(&page, &looks, &lines, &mut findings).is_none() && looks.len() > 1 {
        unchecked.push("first or third angle: no sign, or no feature that shows it".to_owned());
    }
    if looks.len() > 1 && !pair::any(&looks) {
        unchecked.push("views against each other: no two views stand in line".to_owned());
    }
    for (kind, count) in &page.drawing.other {
        if !["LEADER", "TOLERANCE", "MULTILEADER", "WIPEOUT"].contains(kind) {
            unchecked.push(format!("{count} {}", kind.to_lowercase()));
        }
    }
    Ok(Looked {
        findings,
        unchecked,
        counts: [
            looks.len(),
            sizes,
            calls,
            marked.frames.len(),
            marked.datums.len(),
            more.plates.len(),
        ],
    })
}

fn gathered(path: &Path, leaves: &[Leaf]) -> Looked {
    let mut out = Looked {
        findings: Vec::new(),
        unchecked: Vec::new(),
        counts: [0; COUNTED.len()],
    };
    let mut open: Vec<(String, Vec<&str>)> = Vec::new();
    for leaf in leaves {
        let own = match looked(path, &leaf.doc) {
            Ok(own) => own,
            Err(err) => {
                out.unchecked.push(format!("{}: {err}", leaf.name));
                continue;
            }
        };
        out.findings
            .extend(own.findings.into_iter().map(|one| Finding {
                sheet: leaf.name.clone(),
                ..one
            }));
        for (sum, count) in out.counts.iter_mut().zip(own.counts) {
            *sum += count;
        }
        for say in own.unchecked {
            match open.iter_mut().find(|(known, _)| *known == say) {
                Some((_, names)) => names.push(&leaf.name),
                None => open.push((say, vec![leaf.name.as_str()])),
            }
        }
    }
    out.unchecked.extend(open.into_iter().map(|(say, names)| {
        if names.len() == leaves.len() {
            say
        } else {
            format!("{}: {say}", names.join(", "))
        }
    }));
    out
}

pub fn review(path: &Path) -> Result<Review, Broken> {
    let doc = ink::open(path)?;
    let leaves = leaves(&doc).unwrap_or_default();
    let found = if leaves.is_empty() {
        looked(path, &doc)?
    } else {
        gathered(path, &leaves)
    };
    let Looked {
        mut findings,
        mut unchecked,
        counts,
    } = found;
    pile::printed(&doc, &mut findings);
    unchecked.push("strength, fits, whether the part does its job".to_owned());
    findings.sort_by_key(|own| own.sure == Sure::Likely);
    let sheets = (!leaves.is_empty()).then(|| many(leaves.len(), "sheet"));
    let counted = COUNTED.iter().zip(counts);
    let checked = sheets
        .into_iter()
        .chain(counted.map(|(word, count)| many(count, word)))
        .collect();
    let since = changes_of(&doc);
    unchecked.push(if since.is_some() {
        "lines moved by hand since Arc drew it: only texts, sizes, fields and table cells are compared".to_owned()
    } else {
        "what changed since it was drawn: the file holds no Arc record".to_owned()
    });
    Ok(Review {
        since,
        findings,
        checked,
        unchecked,
    })
}
