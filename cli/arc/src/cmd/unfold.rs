mod facts;
mod join;
mod json;
mod kinds;
mod order;
mod reads;
mod room;
mod rules;
mod things;

use arc_paper::flip::{Frame, Reel};
use arc_sys::fs::Fs;

use crate::args::GlobalOpts;
use crate::error::DriveError;
use crate::files::join_path;
use crate::render::{CliOutput, OutputFormat, json_escape};

use facts::{Book, Sheet};
use json::Json;
use reads::Reads;
use rules::Rules;
use things::Thing;

const WIDTH: u32 = 900;
const ABOUT: &str = "One page for each kind of thing placed, in an order in which nothing hides what is still to come. In a picture grey is what stands already and dark on blue is new; a thing inside is drawn through the wall. Places are in mm: x to the right along the machine, y from the front to the back, z up. A rule is a `require` of the design or a clash found by the build: it `holds`, `fails`, or is `not decided yet` while something it names is not placed; `passed over by` names the switch that lets it pass whatever its numbers say; the text in quotes is what Arc says when it breaks. A rule on a size that many things share is told once, on the first page it touches.";

fn slug(name: &str) -> String {
    let text: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    text.trim_matches('-').to_owned()
}

pub fn cmd_unfold(
    fs: &mut dyn Fs,
    file: &str,
    out: Option<&str>,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    if !file.ends_with(".arcl") {
        return Err(DriveError::Usage(format!(
            "`{file}` is not an .arcl file; use `arc show FILE.arcl --unfold`"
        )));
    }
    let draft = crate::sheet::draft(fs, file)?;
    let machine = draft.machine;
    let mut reel = Reel::new(&machine.bodies)?;
    let things = things::all(&machine, &reel);
    if things.is_empty() {
        return Err(DriveError::Usage(format!(
            "`{file}` places nothing, so there are no pages; give it a part that joins things"
        )));
    }
    let kinds = kinds::of(&machine, &things);
    let pages: Vec<&[usize]> = order::of(&things, &kinds.pages, &reel)
        .into_iter()
        .filter_map(|at| kinds.pages.get(at).map(Vec::as_slice))
        .collect();
    let mut frames: Vec<Frame> = Vec::with_capacity(pages.len());
    let mut light: Vec<String> = Vec::new();
    for page in &pages {
        let strong: Vec<String> = page.iter().filter_map(|at| things.get(*at)).flat_map(Thing::names).collect();
        frames.push(Frame { light: light.clone(), strong: strong.clone(), old: Vec::new() });
        light.extend(strong);
    }
    let pictures = reel.pictures(&frames, None, WIDTH)?;
    let stem = file.rsplit('/').next().unwrap_or(file).trim_end_matches(".arcl");
    let folder = out.map_or_else(|| format!("{stem}.unfold"), str::to_owned);
    let names = facts::names(&things, &kinds);
    let rules = Rules::of(&machine, Reads::of(&draft.part, &draft.program, &machine.design.root.path));
    let facts = Book { machine: &machine, things: &things, kinds: &kinds, names, rules, pages: &pages };
    let mut entries = Vec::new();
    for (at, (page, picture)) in pages.iter().zip(&pictures).enumerate() {
        let lead = page.first().and_then(|at| facts.names.get(*at)).map_or("", String::as_str);
        let name = format!("{:02}-{}.png", at + 1, slug(lead));
        fs.write_atomic(&join_path(&folder, &name), picture)?;
        entries.push(facts.page(&Sheet { at, members: page, picture: &name }));
    }
    let book = Json::Object(vec![
        ("file", Json::text(file.to_owned())),
        ("order", Json::text("made")),
        ("about", Json::text(ABOUT)),
        ("pages", Json::List(entries)),
    ]);
    let mut text = String::new();
    book.write(&mut text);
    text.push('\n');
    fs.write_atomic(&join_path(&folder, "pages.json"), text.as_bytes())?;
    let said = format!("{file}: {} pages in {folder}\n", pages.len());
    if global.format == OutputFormat::Json {
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"file\":{},\"folder\":{},\"pages\":{}}}\n",
            json_escape(file),
            json_escape(&folder),
            pages.len()
        )));
    }
    Ok(CliOutput::ok(said))
}
