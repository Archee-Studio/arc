mod changed;
mod facts;
mod join;
mod json;
mod kinds;
mod order;
mod reads;
mod room;
mod rules;
mod things;

use arc_machine::Draft;
use arc_paper::flip::{Frame, Reel};
use arc_sys::fs::Fs;

use crate::args::GlobalOpts;
use crate::error::DriveError;
use crate::files::{join_path, read_utf8, validate_out_path};
use crate::render::{CliOutput, OutputFormat, json_escape};
use crate::saved::Saved;

use changed::{Side, What};
use facts::{Book, SAME_STD, Sheet};
use json::Json;
use kinds::Kinds;
use reads::Reads;
use rules::Rules;
use things::Thing;

const WIDTH: u32 = 900;
const ABOUT: &str = "One page for each kind of thing placed, in an order in which nothing hides what is still to come. In a picture grey is what stands already and dark on blue is new; a thing inside is drawn through the wall. Places are in mm: x to the right along the machine, y from the front to the back, z up. A rule is a `require` of the design or a clash found by the build: it `holds`, `fails`, or is `not decided yet` while something it names is not placed; `passed over by` names the switch that lets it pass whatever its numbers say; the text in quotes is what Arc says when it breaks. A rule on a size that many things share is told once, on the first page it touches.";
const ABOUT_CHANGED: &str = "One page for each thing that differs between the saved version and now: `Added`, `Changed` (another size, shape or kind), `Gone`, and last what only `Moved`; things that moved by the same amount share a page. In a picture grey is the machine as it is now, dark on blue is the thing as it is now, and the thin dashed orange lines are where and how it was. Places are in mm: x to the right along the machine, y from the front to the back, z up. A rule is a `require` of the design or a clash found by the build: it `holds`, `fails`, or is `not decided yet` while something it names is not placed; `passed over by` names the switch that lets it pass whatever its numbers say; the text in quotes is what Arc says when it breaks.";

fn slug(name: &str) -> String {
    let text: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    text.trim_matches('-').to_owned()
}

struct Stage<'a> {
    draft: &'a Draft,
    reel: Reel<'a>,
    things: Vec<Thing<'a>>,
    kinds: Kinds,
}

impl<'a> Stage<'a> {
    fn of(draft: &'a Draft) -> Result<Self, DriveError> {
        let reel = Reel::from_machine(&draft.machine)?;
        let things = things::all(&draft.machine, &reel);
        let kinds = kinds::of(&draft.machine, &things);
        Ok(Self { draft, reel, things, kinds })
    }

    fn pages(&self) -> Vec<&[usize]> {
        let order = order::of(&self.things, &self.kinds.pages, &self.reel);
        order.into_iter().filter_map(|at| self.kinds.pages.get(at).map(Vec::as_slice)).collect()
    }

    fn book<'b>(&'b self, pages: &'b [&'b [usize]]) -> Book<'b> {
        let machine = &self.draft.machine;
        let reads = Reads::of(&self.draft.part, &self.draft.program, &machine.design.root.path);
        Book {
            machine,
            things: &self.things,
            kinds: &self.kinds,
            names: facts::names(&self.things, &self.kinds),
            rules: Rules::of(machine, reads),
            pages,
        }
    }

    fn names(&self, page: &[usize]) -> Vec<String> {
        page.iter().filter_map(|at| self.things.get(*at)).flat_map(Thing::names).collect()
    }
}

struct Leaf {
    name: String,
    picture: Vec<u8>,
    page: Json,
}

fn file_name(at: usize, book: &Book<'_>, page: &[usize]) -> String {
    let lead = page.first().and_then(|at| book.names.get(*at)).map_or("", String::as_str);
    format!("{:02}-{}.png", at + 1, slug(lead))
}

fn made(now: &mut Stage<'_>) -> Result<Vec<Leaf>, DriveError> {
    let mut light: Vec<String> = Vec::new();
    let mut frames = Vec::new();
    for page in now.pages() {
        let strong = now.names(page);
        frames.push(Frame { light: light.clone(), strong: strong.clone(), old: Vec::new() });
        light.extend(strong);
    }
    let pictures = now.reel.pictures(&frames, None, WIDTH)?;
    let pages = now.pages();
    let book = now.book(&pages);
    let leaf = |(at, (page, picture)): (usize, (&&[usize], Vec<u8>))| {
        let name = file_name(at, &book, page);
        let page = book.page(&Sheet { at, members: page, picture: &name, change: None });
        Leaf { name, picture, page }
    };
    Ok(pages.iter().zip(pictures).enumerate().map(leaf).collect())
}

fn changed(now: &mut Stage<'_>, was: &Stage<'_>) -> Result<Vec<Leaf>, DriveError> {
    let (pages, before) = (now.pages(), was.pages());
    let (book, old) = (now.book(&pages), was.book(&before));
    let sides = [(&book, now.draft), (&old, was.draft)].map(|(book, draft)| Side { book, part: &draft.part });
    let changes = changed::of(&sides[0], &sides[1]);
    let all = now.names(&(0..now.things.len()).collect::<Vec<_>>());
    let mut frames = Vec::new();
    let mut leaves = Vec::new();
    for (at, change) in changes.iter().enumerate() {
        let strong = now.names(&change.now);
        let light = all.iter().filter(|name| !strong.contains(name)).cloned().collect();
        frames.push(Frame { light, strong, old: was.names(&change.was) });
        let (book, members) = if change.what == What::Gone { (&old, &change.was) } else { (&book, &change.now) };
        let name = file_name(at, book, members);
        let sheet = Sheet { at, members, picture: &name, change: Some(change) };
        let alone = change.what != What::Moved || pages.iter().any(|page| members.iter().all(|one| page.contains(one)));
        let page = if alone { book.page(&sheet) } else { book.moved(&sheet, &change.lines) };
        leaves.push(Leaf { name, picture: Vec::new(), page });
    }
    let pictures = now.reel.pictures(&frames, Some(&was.reel), WIDTH)?;
    for (leaf, picture) in leaves.iter_mut().zip(pictures) {
        leaf.picture = picture;
    }
    Ok(leaves)
}

pub fn cmd_unfold(
    fs: &mut dyn Fs,
    file: &str,
    out: Option<&str>,
    since: Option<&str>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    if let Some(folder) = out {
        validate_out_path(fs, folder)?;
    }
    if !file.ends_with(".arcl") {
        return Err(DriveError::Usage(format!(
            "`{file}` is not an .arcl file; use `arc show FILE.arcl --unfold`"
        )));
    }
    let draft = crate::sheet::draft(file, &|path| read_utf8(fs, path).ok())?;
    let mut now = Stage::of(&draft)?;
    if now.things.is_empty() {
        return Err(DriveError::Usage(format!(
            "`{file}` places nothing, so there are no pages; give it a part that joins things"
        )));
    }
    let leaves = match since {
        None => made(&mut now)?,
        Some(since) => {
            let (saved, path) = Saved::find(fs, since, file)?;
            let was = crate::sheet::draft(&path, &|path| saved.read(path));
            let was = was.map_err(|err| DriveError::Usage(format!("`{file}` as saved in `{since}` does not solve, so it cannot be compared: {err}")))?;
            changed(&mut now, &Stage::of(&was)?)?
        }
    };
    let stem = file.rsplit('/').next().unwrap_or(file).trim_end_matches(".arcl");
    let folder = out.map_or_else(|| format!("{stem}.unfold"), str::to_owned);
    let count = leaves.len();
    let book = join_path(&folder, "pages.json");
    let before = read_utf8(fs, &book).unwrap_or_default();
    for name in fs.list(&folder).unwrap_or_default() {
        let name = name.rsplit('/').next().unwrap_or(&name);
        let ours = before.contains(&format!("\"picture\":\"{name}\""));
        if ours && !leaves.iter().any(|leaf| leaf.name == name) {
            fs.remove(&join_path(&folder, name))?;
        }
    }
    let mut entries = Vec::new();
    for leaf in leaves {
        fs.write_atomic(&join_path(&folder, &leaf.name), &leaf.picture)?;
        entries.push(leaf.page);
    }
    let mut fields = vec![
        ("file", Json::text(file.to_owned())),
        ("order", Json::text(if since.is_some() { "changed" } else { "made" })),
        ("about", Json::text(if since.is_some() { ABOUT_CHANGED } else { ABOUT })),
        ("pages", Json::List(entries)),
    ];
    if let Some(since) = since {
        fields.insert(2, ("since", Json::text(since.to_owned())));
    }
    let mut text = String::new();
    Json::Object(fields).write(&mut text);
    text.push('\n');
    fs.write_atomic(&book, text.as_bytes())?;
    if global.format == OutputFormat::Json {
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"file\":{},\"folder\":{},\"pages\":{count}}}\n",
            json_escape(file),
            json_escape(&folder),
        )));
    }
    Ok(CliOutput::ok(match since {
        Some(since) if count == 0 => format!("{file}: nothing differs from {since}\n{SAME_STD}\n"),
        Some(since) => format!("{file}: {count} pages of what differs from {since} in {folder}\n"),
        None => format!("{file}: {count} pages in {folder}\n"),
    }))
}
