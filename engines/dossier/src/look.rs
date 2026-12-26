use std::path::Path;

use arc_design::{Fault, Holds, Node, Value, Word, word};

pub const HINT: &str = "dossier";
pub const WORDS: [Word; 14] = [
    word(
        "layout",
        Holds::Plain("text"),
        "report layout profile: technical, brief, or compliance",
    ),
    word(
        "organisation",
        Holds::Plain("text"),
        "printed on the title page or report header",
    ),
    word(
        "department",
        Holds::Plain("text"),
        "printed below the organisation on the title page or report header",
    ),
    word(
        "document_id",
        Holds::Plain("text"),
        "document identifier printed on the title page or report header",
    ),
    word(
        "author",
        Holds::Plain("text"),
        "author printed on the title page and sign-off block",
    ),
    word(
        "reviewer",
        Holds::Plain("text"),
        "reviewer printed on the title page and sign-off block",
    ),
    word(
        "look",
        Holds::Plain("text"),
        "a Typst file beside the design that changes how the dossier looks",
    ),
    word(
        "revision",
        Holds::Plain("text"),
        "printed on the title page",
    ),
    word("date", Holds::Plain("text"), "printed on the title page"),
    word(
        "chapter",
        Holds::Plain("text"),
        "on a part: its sums go into this chapter, beside every part that names it",
    ),
    word(
        "rank",
        Holds::Plain("number"),
        "on a part: where its chapter stands, lower first",
    ),
    word(
        "why",
        Holds::Plain("text"),
        "on a part: one sentence on what it is for",
    ),
    word(
        "shows",
        Holds::Plain("list"),
        "on a part with a chapter: the results its chapter works out, with what they need",
    ),
    word(
        "gaps",
        Holds::Plain("list"),
        "on a part: what its sums leave out, named in the dossier",
    ),
];

fn fault(root: &Node, message: String, fix: String) -> Fault {
    Fault {
        path: root.path.clone(),
        message,
        fix,
    }
}

pub(super) fn told(root: &Node, word: &str) -> String {
    let value = root.hint(HINT, word);
    value.map_or_else(String::new, |value| {
        value
            .text()
            .map_or_else(|| value.to_string(), str::to_owned)
    })
}

pub(super) fn check_words(root: &Node) -> Result<(), Fault> {
    if let Some(Value::Record(fields)) = root.fact(HINT)
        && let Some((name, _)) = fields
            .iter()
            .find(|(name, _)| !WORDS.iter().any(|word| word.name == name))
    {
        let message = format!("`dossier` has no word `{name}`");
        let fix = format!("use one of {}", WORDS.map(|word| word.name).join(", "));
        return Err(fault(root, message, fix));
    }
    Ok(())
}

pub(super) fn look(file: &str, root: &Node) -> Result<Option<String>, Fault> {
    check_words(root)?;
    let name = told(root, "look");
    if name.is_empty() {
        return Ok(None);
    }
    let path = Path::new(file).with_file_name(&name);
    std::fs::read_to_string(&path).map(Some).map_err(|why| {
        let message = format!("the look `{}` cannot be read: {why}", path.display());
        let fix = "name a Typst file beside the design, or leave `look` out".to_owned();
        fault(root, message, fix)
    })
}
