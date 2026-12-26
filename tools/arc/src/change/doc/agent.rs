use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use acadrust::CadDocument;
use arc_cad::{Crop, png_crop};
use arc_geom::sheet::Sheet as Scene;
use arc_geom::sheet::ops::{Act, Dropped, SheetOp};
use arc_geom::sheet::{Ask, Diff, DomError, Snapshot, diff, quoted, snapshot, strays};
use arc_geom::{BBox, Point};
use arc_syntax::Lines as _;
use serde::Deserialize;

use super::file::{open, saved};
use super::sheet::{Form, Sheet};
use super::verdict::{Doubt, SheetCheck, Verdict, judged};
use crate::Outcome;
use crate::change::ops::{self, Edited};

const MODEL: &str = "Model";
const SAID_MOST: usize = 400;
const PICTURE_WIDE: u32 = 1280;

#[derive(Debug)]
pub struct Changed {
    pub verdict: Verdict,
    pub bytes: Option<Vec<u8>>,
    pub applied: u32,
    pub dropped: Vec<Dropped>,
    pub handle_map: BTreeMap<String, String>,
    pub diff: Diff,
    pub picture: Result<Option<Vec<u8>>, String>,
}

impl Changed {
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = self.verdict.text();
        let all = usize::try_from(self.applied)
            .unwrap_or(usize::MAX)
            .saturating_add(self.dropped.len());
        if self.bytes.is_some() {
            out.line(format_args!("applied {} of {all} ops", self.applied));
        } else {
            out.line(format_args!(
                "{} of {all} ops can be applied; tried without saving, they give:",
                self.applied
            ));
        }
        if !self.handle_map.is_empty() {
            let named = self.handle_map.iter();
            let named: Vec<String> = named
                .map(|(from, to)| format!("{} is {to}", quoted(from, SAID_MOST)))
                .collect();
            out.line(format_args!("new handles: {}", named.join(", ")));
        }
        out.push_str(&self.diff.text);
        out
    }

    fn land(&mut self, save: impl FnOnce() -> Result<Vec<u8>, String>) {
        if !self.verdict.withholds() {
            match save() {
                Ok(bytes) => self.bytes = Some(bytes),
                Err(said) => self.verdict.add(Doubt::Failed {
                    check: SheetCheck::Saved,
                    handle: None,
                    said: told_once(&said),
                }),
            }
        }
        if self.bytes.is_none() {
            self.handle_map.clear();
        }
    }
}

fn told_once(said: &str) -> String {
    let lines = said.lines().map(str::trim);
    let kept: Vec<&str> = lines.take_while(|own| !own.starts_with("fix:")).collect();
    kept.join("; ")
}

fn seen(doc: &CadDocument, view: Option<&str>) -> Result<Scene, String> {
    let found = arc_drawing::scene_of(doc, view);
    let found = match (view, found) {
        (None, Err(_)) => arc_drawing::scene_of(doc, Some(MODEL))?,
        (_, found) => found?,
    };
    found.ok_or_else(|| {
        format!(
            "the drawing has no layout {}\n    fix: leave the layout out to use the fullest one; a numbered view of the read is an area, ask for its x and y as `region`\n",
            quoted(view.unwrap_or(MODEL), SAID_MOST)
        )
    })
}

fn named(
    doc: &CadDocument,
    scene: &Scene,
    handles: &[String],
) -> Result<(Vec<String>, String), String> {
    if handles.iter().all(|own| arc_drawing::folded(own).is_none()) {
        return Ok((handles.to_vec(), String::new()));
    }
    let parts = arc_drawing::rolled_parts(scene, &arc_drawing::numbered(doc));
    let handles = parts.unfold(handles)?;
    let notes = parts.noted(&handles);
    Ok((handles, notes))
}

fn unfolded<'a>(
    doc: &CadDocument,
    view: Option<&str>,
    ops: &'a [SheetOp],
) -> Result<Cow<'a, [SheetOp]>, String> {
    let mut handles = ops.iter().flat_map(|op| &op.handles);
    if handles.all(|own| arc_drawing::folded(own).is_none()) {
        return Ok(Cow::Borrowed(ops));
    }
    let scene = seen(doc, view)?;
    let parts = arc_drawing::rolled_parts(&scene, &arc_drawing::numbered(doc));
    let mut out = ops.to_vec();
    for op in &mut out {
        op.handles = parts
            .unfold(&op.handles)
            .map_err(|err| format!("op {}: {err}", op.id))?;
    }
    Ok(Cow::Owned(out))
}

fn halved(
    sheet: &Sheet,
    view: Option<&str>,
    given: &[SheetOp],
    ops: &[SheetOp],
) -> Result<String, String> {
    let whole = |own: &&SheetOp| {
        matches!(
            own.act,
            Act::Move(_)
                | Act::Copy(_)
                | Act::Delete(_)
                | Act::Rotate(_)
                | Act::Scale(_)
                | Act::Mirror(_)
        )
    };
    let bare: BTreeSet<String> = given
        .iter()
        .filter(whole)
        .flat_map(|op| &op.handles)
        .filter(|own| arc_drawing::folded(own).is_none())
        .cloned()
        .collect();
    if bare.is_empty() {
        return Ok(String::new());
    }
    let doc = sheet.before();
    let parts = arc_drawing::rolled_parts(&seen(doc, view)?, &arc_drawing::numbered(doc));
    let touched = ops
        .iter()
        .filter(whole)
        .flat_map(|op| &op.handles)
        .map(|own| own.to_uppercase())
        .collect();
    Ok(parts.halved(&bare, &touched))
}

fn unread(err: &DomError) -> String {
    format!(
        "{err}\n    fix: `arc read DRAWING sheet` lists the layers, parts, groups and handles\n"
    )
}

fn found(doc: &CadDocument, scene: &Scene, ask: &Ask<'_>, name: &str) -> Result<Snapshot, String> {
    let parts = arc_drawing::rolled_parts(scene, &arc_drawing::numbered(doc));
    let Some(held) = parts.find(name)? else {
        return Err(unread(&DomError::Part(name.to_owned())));
    };
    if !ask.handles.is_empty() {
        return Err(format!(
            "part {} and handles do not go together in one read\n    fix: give one of them\n",
            quoted(name, SAID_MOST)
        ));
    }
    let handles: Vec<&str> = held.iter().map(String::as_str).collect();
    let ask = Ask {
        part: None,
        handles: &handles,
        ..*ask
    };
    let mut out = snapshot(scene, &ask).map_err(|err| unread(&err))?;
    out.text.push_str(&parts.noted(&held));
    Ok(out)
}

fn told(doc: &CadDocument, scene: &Scene, ask: &Ask<'_>) -> Result<Snapshot, String> {
    let handles: Vec<String> = ask.handles.iter().map(|own| (*own).to_owned()).collect();
    let loose = handles.iter().all(|own| arc_drawing::folded(own).is_none());
    let (handles, notes) = named(doc, scene, &handles)?;
    let handles: Vec<&str> = handles.iter().map(String::as_str).collect();
    let ask = &Ask {
        handles: &handles,
        ..*ask
    };
    let mut out = match snapshot(scene, ask) {
        Err(DomError::Part(name)) => found(doc, scene, ask, &name)?,
        read => read.map_err(|err| unread(&err))?,
    };
    out.text.push_str(&notes);
    if ask.whole() {
        let mut said = arc_drawing::titled_text(scene);
        said.push_str(&arc_drawing::rolled_text(
            scene,
            &arc_drawing::numbered(doc),
        ));
        out.text.insert_str(out.opening, &said);
    } else if loose && ask.part.is_none() && ask.block.is_none() {
        let parts = arc_drawing::rolled_parts(scene, &arc_drawing::numbered(doc));
        out.text.insert_str(out.opening, &parts.within(&out.shown));
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Limits<'a> {
    pub busy: &'a [&'a str],
    pub area: Option<Area<'a>>,
}

#[derive(Clone, Copy, Debug)]
pub struct Area<'a> {
    pub view: &'a str,
    pub corners: [f64; 4],
}

fn outside(sheet: &Sheet, was: &Scene, now: &Scene, area: Area<'_>) -> Result<Vec<String>, String> {
    let corners = Some(boxed(area.corners)?);
    if was.layout.eq_ignore_ascii_case(area.view) {
        return Ok(strays(was, now, corners));
    }
    let view = Some(area.view);
    let mut out = strays(
        &seen(sheet.before(), view)?,
        &seen(&sheet.doc, view)?,
        corners,
    );
    if !was.layout.eq_ignore_ascii_case(MODEL) {
        let page = |own: &Scene| Scene {
            model: None,
            ..own.clone()
        };
        let more = strays(&page(was), &page(now), None);
        out.extend(more.into_iter().filter(|own| !own.starts_with("layer ")));
    }
    Ok(out)
}

fn boxed([ax, ay, bx, by]: [f64; 4]) -> Result<BBox, String> {
    if ![ax, ay, bx, by].iter().all(|own| own.is_finite()) || ax >= bx || ay >= by {
        return Err("a marked area needs finite corners, the low one first".to_owned());
    }
    Ok(BBox {
        min: Point::new(ax, ay),
        max: Point::new(bx, by),
    })
}

fn tried(
    sheet: &mut Sheet,
    view: Option<&str>,
    ops: &[SheetOp],
    limits: Limits<'_>,
) -> Result<Changed, String> {
    let was = seen(sheet.before(), view)?;
    let view = Some(was.layout.as_str());
    let edited = ops::run(sheet, view, ops)?;
    let now = seen(&sheet.doc, view)?;
    let diff = diff(&was, &now);
    let mut verdict = judged(sheet, &edited.dropped, &diff, limits.busy);
    if let Some(area) = limits.area {
        let handles = outside(sheet, &was, &now, area)?;
        if !handles.is_empty() {
            verdict.add(Doubt::Outside { handles });
        }
    }
    Ok(Changed {
        verdict,
        bytes: None,
        applied: edited.applied,
        dropped: edited.dropped,
        handle_map: edited.handle_map,
        diff,
        picture: Ok(None),
    })
}

fn form(ext: &str) -> Result<Form, String> {
    Form::of(&format!("drawing.{ext}"))
        .ok_or_else(|| format!("a .{ext} file is no DXF or DWG drawing"))
}

pub fn sheet_edit(
    bytes: &[u8],
    ext: &str,
    view: Option<&str>,
    ops: &[SheetOp],
) -> Result<Edited, String> {
    let form = form(ext)?;
    if ops
        .iter()
        .flat_map(|op| &op.handles)
        .all(|own| arc_drawing::folded(own).is_none())
    {
        return ops::edit(bytes, form, view, ops);
    }
    let sheet = Sheet::read(bytes.to_vec(), form)?;
    ops::edit(bytes, form, view, &unfolded(&sheet.doc, view, ops)?)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Skip,
    Take,
}

fn pictured(
    doc: &CadDocument,
    view: Option<&str>,
    handles: &[String],
) -> Result<Option<Vec<u8>>, String> {
    let Some(own) = arc_drawing::close_up(doc, view, handles)? else {
        return Ok(None);
    };
    let crop = Crop {
        low: own.low,
        high: own.high,
        wide: PICTURE_WIDE,
    };
    png_crop(&own.plot, &crop).map(Some)
}

pub fn sheet_change(
    bytes: &[u8],
    ext: &str,
    view: Option<&str>,
    ops: &[SheetOp],
    limits: Limits<'_>,
    look: Look,
) -> Result<Changed, String> {
    let form = form(ext)?;
    let mut sheet = Sheet::read(bytes.to_vec(), form)?;
    let given = ops;
    let ops = &*unfolded(&sheet.doc, view, given)?;
    let mut out = tried(&mut sheet, view, ops, limits)?;
    let halved = halved(&sheet, view, given, ops)?;
    out.diff.text.insert_str(0, &halved);
    out.land(|| {
        if ops.is_empty() {
            Ok(bytes.to_vec())
        } else {
            ops::saved(&sheet, form).map(|saved| saved.bytes)
        }
    });
    if look == Look::Take && out.bytes.is_some() && !out.diff.lettered.is_empty() {
        out.picture = pictured(&sheet.doc, view, &out.diff.lettered);
    }
    Ok(out)
}

pub fn sheet_read(
    bytes: &[u8],
    ext: &str,
    view: Option<&str>,
    ask: &Ask<'_>,
) -> Result<Snapshot, String> {
    let sheet = Sheet::read(bytes.to_vec(), form(ext)?)?;
    told(&sheet.doc, &seen(&sheet.doc, view)?, ask)
}

pub(crate) struct Drawing {
    doc: CadDocument,
    scene: Scene,
}

impl Drawing {
    pub(crate) fn open(file: &str, view: Option<&str>) -> Result<Self, String> {
        let sheet = Sheet::open(file)
            .map_err(|err| format!("{err}\n    fix: `sheet` reads a .dxf or .dwg drawing\n"))?;
        let scene = seen(&sheet.doc, view)?;
        Ok(Self {
            doc: sheet.doc,
            scene,
        })
    }

    pub(crate) fn told(&self, ask: &Ask<'_>) -> Result<String, String> {
        told(&self.doc, &self.scene, ask).map(|own| own.text)
    }
}

pub(crate) fn listed(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("json"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Marked {
    view: String,
    corners: [f64; 4],
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    ops: Vec<SheetOp>,
    #[serde(default)]
    view: Option<String>,
    #[serde(default)]
    busy: Vec<String>,
    #[serde(default)]
    area: Option<Marked>,
    #[serde(default)]
    base_revision: Option<String>,
    #[serde(default)]
    revert_to: Option<String>,
}

fn body(path: &str) -> Result<Batch, String> {
    let text =
        std::fs::read_to_string(path).map_err(|err| format!("{path} cannot be read: {err}\n"))?;
    let read = if text.trim_start().starts_with('[') {
        serde_json::from_str(&text).map(|ops| Batch {
            ops,
            ..Batch::default()
        })
    } else {
        serde_json::from_str(&text)
    };
    let read = read.map_err(|err| {
        format!(
            "{path} holds no list of ops: {err}\n    fix: write {{\"view\": \"Model\", \"ops\": [{{\"id\": \"1\", \"kind\": \"move\", \"handles\": [\"2A\"], \"params\": {{\"dx\": 5, \"dy\": 0}}}}]}}\n"
        )
    })?;
    if read.base_revision.is_some() || read.revert_to.is_some() {
        return Err(format!(
            "{path} names a revision, and a drawing file has none\n    fix: leave out base_revision and revert_to\n"
        ));
    }
    Ok(read)
}

fn asked(edits: &[String]) -> Result<Batch, String> {
    let mut out = Batch::default();
    for path in edits {
        if !listed(path) {
            return Err(format!(
                "{path} and a .json list of ops do not go together in one call\n    fix: run them as two calls, the second on the drawing the first wrote\n"
            ));
        }
        let own = body(path)?;
        if out.view.is_some() && own.view.is_some() && out.view != own.view {
            return Err(format!(
                "{path} edits another layout than the file before it\n    fix: run one call for each layout\n"
            ));
        }
        out.view = out.view.or(own.view);
        out.ops.extend(own.ops);
        out.busy.extend(own.busy);
        out.area = own.area.or(out.area);
    }
    if out.ops.is_empty() {
        return Err("the list of ops is empty\n    fix: give one op or more\n".to_owned());
    }
    Ok(out)
}

pub(in crate::change) fn run(
    file: &str,
    edits: &[String],
    to: Option<Form>,
) -> Result<(Changed, String), String> {
    let asked = asked(edits)?;
    let mut sheet = open(file)?;
    let form = to.unwrap_or_else(|| sheet.form());
    let busy: Vec<&str> = asked.busy.iter().map(String::as_str).collect();
    let limits = Limits {
        busy: &busy,
        area: asked.area.as_ref().map(|own| Area {
            view: &own.view,
            corners: own.corners,
        }),
    };
    let done = tried(&mut sheet, asked.view.as_deref(), &asked.ops, limits);
    let mut done = done.map_err(|err| {
        let ending = if err.ends_with('\n') { "" } else { "\n" };
        format!("{file}: {err}{ending}")
    })?;
    let mut kept = String::from("the new file reads back as drawn");
    done.land(|| saved(&sheet, file, form, &mut kept));
    let mut said = done.text();
    if done.bytes.is_some() {
        said.push_str(&kept);
    }
    Ok((done, said))
}

pub(in crate::change) fn check(file: &str, edits: &[String]) -> Outcome {
    let (done, mut said) = run(file, edits, None)?;
    said.line(format_args!("nothing was written"));
    Ok((said, done.verdict == Verdict::Direct))
}

pub(in crate::change) fn write(
    file: &str,
    edits: &[String],
    to: Form,
) -> Result<(String, Vec<u8>), String> {
    let (done, said) = run(file, edits, Some(to))?;
    match done.bytes {
        Some(bytes) => Ok((said, bytes)),
        None => Err(format!(
            "{said}nothing was written\n    fix: repair each line marked * and run it again\n"
        )),
    }
}
