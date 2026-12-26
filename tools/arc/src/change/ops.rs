mod block;
mod draw;
mod more;
mod shape;
mod style;

use std::collections::BTreeMap;

use acadrust::entities::EntityType;
use acadrust::types::{Matrix3, Transform};
use acadrust::{CadDocument, Handle, Vector3};
use arc_drawing::Space;
use arc_geom::sheet::Sweep;
use arc_geom::sheet::ops::{Act, BunchVerb, Dropped, SheetOp};

use super::act::{bare, carry, delete, picture, put};
use super::find::Target;
use super::give::spot;
use crate::change::doc::raw;
use crate::change::doc::sheet::{Form, Saved, Sheet};
use crate::change::layout::bunch;
use crate::change::layout::redraw;
use crate::change::layout::rhythm::Rhythm;
use crate::change::layout::tie;
use crate::change::sizes::reshape;
use block::{attributed, xref};
use draw::{created, replaced};
pub(super) use more::escaped;
use style::{layered, propped};

type Done<T> = Result<T, String>;

#[derive(Debug, Default)]
pub struct Edited {
    pub bytes: Vec<u8>,
    pub applied: u32,
    pub dropped: Vec<Dropped>,
    pub handle_map: BTreeMap<String, String>,
}

pub(super) fn edit(bytes: &[u8], form: Form, view: Option<&str>, ops: &[SheetOp]) -> Done<Edited> {
    let mut sheet = Sheet::read(bytes.to_vec(), form)?;
    let mut out = run(&mut sheet, view, ops)?;
    out.bytes = kept(&sheet, form, &out, bytes)?;
    Ok(out)
}

pub(super) fn kept(sheet: &Sheet, form: Form, out: &Edited, bytes: &[u8]) -> Done<Vec<u8>> {
    if out.applied == 0 {
        Ok(bytes.to_vec())
    } else {
        Ok(saved(sheet, form)?.bytes)
    }
}

pub(super) fn run(sheet: &mut Sheet, view: Option<&str>, ops: &[SheetOp]) -> Done<Edited> {
    ran(&mut sheet.doc, view, ops, |_, _, _| {})
}

pub(super) fn ran(
    doc: &mut CadDocument,
    view: Option<&str>,
    ops: &[SheetOp],
    mut watch: impl FnMut(&CadDocument, &SheetOp, &BTreeMap<String, String>),
) -> Done<Edited> {
    let space = arc_drawing::space(doc, view)?;
    let mut names = BTreeMap::new();
    let mut out = Edited::default();
    for op in ops {
        watch(doc, op, &names);
        let (was, known) = (doc.clone(), names.clone());
        let rhythm = Rhythm::of(doc, op, &names, space.as_ref());
        match one(doc, op, &mut names, space.as_ref()) {
            Ok(()) => {
                if let Some(rhythm) = rhythm {
                    rhythm.keep(doc, &names);
                }
                out.applied += 1;
            }
            Err(reason) => {
                *doc = was;
                names = known;
                out.dropped.push(Dropped {
                    op: op.id.clone(),
                    reason,
                    target: op.handles.first().cloned().unwrap_or_default(),
                });
            }
        }
    }
    out.handle_map = names;
    Ok(out)
}

pub(super) fn saved(sheet: &Sheet, form: Form) -> Done<Saved> {
    let saved = sheet.save(form)?;
    let grave: Vec<&raw::Drift> = saved.drifts.iter().filter(|drift| drift.grave()).collect();
    if let Some(first) = grave.first() {
        return Err(format!(
            "{} records would come back different, such as {:X} ({}: {}), so nothing was saved",
            grave.len(),
            first.handle,
            first.kind,
            first.word
        ));
    }
    let want = &sheet.doc.header.current_layer_name;
    if !saved.current_layer.eq_ignore_ascii_case(want) {
        return Err(format!(
            "the saved drawing would draw on {} instead of {want}, so nothing was saved",
            saved.current_layer
        ));
    }
    Ok(saved)
}

fn one(
    doc: &mut CadDocument,
    op: &SheetOp,
    names: &mut BTreeMap<String, String>,
    space: Option<&Space>,
) -> Done<()> {
    match &op.act {
        Act::Move(by) => {
            let way = Transform::from_translation(Vector3::new(by.dx, by.dy, 0.0));
            moved(doc, op, names, &[by.dx, by.dy], &way, Letters::Carried)
        }
        Act::Rotate(turn) => {
            let about = Vector3::new(turn.cx, turn.cy, 0.0);
            let way = Transform::from_rotation_with_origin(
                Vector3::UNIT_Z,
                turn.angle.to_radians(),
                about,
            );
            moved(
                doc,
                op,
                names,
                &[turn.angle, turn.cx, turn.cy],
                &way,
                Letters::Carried,
            )
        }
        Act::Scale(grow) => {
            if grow.factor <= 0.0 {
                return Err("the scale factor must be more than 0".to_owned());
            }
            let about = Vector3::new(grow.cx, grow.cy, 0.0);
            let k = Vector3::new(grow.factor, grow.factor, grow.factor);
            let way = Transform::from_scaling_with_origin(k, about);
            moved(
                doc,
                op,
                names,
                &[grow.factor, grow.cx, grow.cy],
                &way,
                Letters::Carried,
            )
        }
        Act::Mirror(line) => {
            let (a, b) = (
                Vector3::new(line.x0, line.y0, 0.0),
                Vector3::new(line.x1, line.y1, 0.0),
            );
            if (a - b).length() <= f64::EPSILON {
                return Err("a mirror line needs two different points".to_owned());
            }
            let way = Transform::from_mirror_line(a, b);
            moved(
                doc,
                op,
                names,
                &[line.x0, line.y0, line.x1, line.y1],
                &way,
                Letters::Placed,
            )
        }
        Act::Copy(copy) => {
            finite(&[copy.dx, copy.dy])?;
            let way = Transform::from_translation(Vector3::new(copy.dx, copy.dy, 0.0));
            copied(doc, op, names, &way, &copy.new_handles)
        }
        Act::Delete(_) => {
            for handle in targets(doc, op, names, Use::Delete)? {
                delete(doc, &Target::Drawn(handle))?;
            }
            Ok(())
        }
        Act::SetProps(props) => propped(doc, op, names, props),
        Act::Create(create) => created(doc, op, names, space, create),
        Act::Replace(replacement) => replaced(doc, op, names, replacement),
        Act::Group(bunch) => {
            let members = targets(doc, op, names, Use::Read)?;
            match bunch.action {
                BunchVerb::Make => bunch::make(doc, &members),
                BunchVerb::Split => bunch::split(doc, &members),
            }
        }
        Act::Layer(action) => layered(doc, action),
        Act::Xref(action) => xref(doc, action),
        Act::Att(value) => attributed(doc, op, names, value),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Letters {
    Carried,
    Placed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Read,
    Change,
    Shift,
    Delete,
    Geometry,
    Note,
}

fn finite(values: &[f64]) -> Done<()> {
    if values.iter().all(|value| value.is_finite()) {
        Ok(())
    } else {
        Err("a number in this op is not a number".to_owned())
    }
}

fn hex(handle: Handle) -> String {
    format!("{:X}", handle.value())
}

fn found(
    doc: &CadDocument,
    names: &BTreeMap<String, String>,
    name: &str,
    how: Use,
) -> Done<Handle> {
    let real = names.get(name).map_or(name, String::as_str);
    let missing = || format!("handle {name} is not on the sheet");
    let value = u64::from_str_radix(real, 16).ok().ok_or_else(missing)?;
    let handle = Handle::new(value);
    let entity = doc.get_entity(handle).ok_or_else(missing)?;
    let owner = entity.common().owner_handle;
    let shown = doc.block_records.iter().any(|record| {
        record.handle == owner
            && (record.is_model_space() || record.is_paper_space() || !record.layout.is_null())
    });
    if !shown {
        return Err(missing());
    }
    if how == Use::Read {
        return Ok(handle);
    }
    let what = super::facts::kind(entity);
    match entity {
        EntityType::Line(_)
        | EntityType::LwPolyline(_)
        | EntityType::Circle(_)
        | EntityType::Arc(_)
        | EntityType::Ellipse(_)
        | EntityType::Spline(_)
        | EntityType::Text(_)
        | EntityType::MText(_)
        | EntityType::Insert(_)
        | EntityType::Table(_)
        | EntityType::Hatch(_)
        | EntityType::Point(_)
        | EntityType::Solid(_) => {}
        EntityType::Dimension(_) if matches!(how, Use::Delete | Use::Geometry | Use::Shift) => {}
        EntityType::Tolerance(_) | EntityType::Leader(_)
            if matches!(how, Use::Delete | Use::Note | Use::Shift) => {}
        EntityType::MultiLeader(_) if how != Use::Geometry => {}
        EntityType::Polyline2D(own) if how != Use::Delete && reshape::fitted(own) => {
            return Err(format!(
                "{name} is a fitted polyline of the old kind, which cannot be changed here yet"
            ));
        }
        EntityType::Polyline2D(_) => {}
        EntityType::Polyline(_)
        | EntityType::Polyline3D(_)
        | EntityType::PolyfaceMesh(_)
        | EntityType::PolygonMesh(_)
            if how != Use::Delete =>
        {
            return Err(format!(
                "{name} is a 3D polyline or mesh, which cannot be changed here yet"
            ));
        }
        EntityType::Polyline(_)
        | EntityType::Polyline3D(_)
        | EntityType::PolyfaceMesh(_)
        | EntityType::PolygonMesh(_) => {}
        _ => return Err(format!("this {what} ({name}) cannot be edited here yet")),
    }
    open(doc, &entity.common().layer)?;
    Ok(handle)
}

fn open(doc: &CadDocument, layer: &str) -> Done<()> {
    if doc.layers.get(layer).is_some_and(|own| own.flags.locked) {
        return Err(format!(
            "layer {layer} is locked: unlock it to change what is on it"
        ));
    }
    Ok(())
}

fn targets(
    doc: &CadDocument,
    op: &SheetOp,
    names: &BTreeMap<String, String>,
    how: Use,
) -> Done<Vec<Handle>> {
    if op.handles.is_empty() {
        return Err(format!("`{}` needs the handles it changes", op.act.kind()));
    }
    op.handles
        .iter()
        .map(|name| found(doc, names, name, how))
        .collect()
}

fn moved(
    doc: &mut CadDocument,
    op: &SheetOp,
    names: &BTreeMap<String, String>,
    numbers: &[f64],
    way: &Transform,
    letters: Letters,
) -> Done<()> {
    finite(numbers)?;
    let picked = targets(doc, op, names, Use::Shift)?;
    let sweep = (!matches!(op.act, Act::Move(_))).then(|| swept(way));
    for handle in &picked {
        let handle = *handle;
        if let Some(sweep) = sweep {
            match doc.get_entity(handle) {
                Some(EntityType::Dimension(_)) => {
                    redraw::sweep(doc, handle, sweep)?;
                    continue;
                }
                Some(EntityType::Leader(_) | EntityType::Tolerance(_)) => {
                    tie::sweep(doc, handle, &sweep, &picked)?;
                    continue;
                }
                _ => {}
            }
        }
        if matches!(doc.get_entity(handle), Some(EntityType::Table(_))) && !rigid(way) {
            return Err(format!(
                "{} is a table, which keeps its size and its reading side: move, turn or copy it",
                hex(handle)
            ));
        }
        let lettered = matches!(
            doc.get_entity(handle),
            Some(EntityType::Text(_) | EntityType::MText(_))
        );
        if letters == Letters::Placed && lettered {
            let at = doc
                .get_entity(handle)
                .and_then(placed)
                .unwrap_or(Vector3::ZERO);
            let shift = Transform::from_translation(way.apply(at) - at);
            carry(doc, handle, &shift);
        } else {
            carry(doc, handle, way);
        }
    }
    Ok(())
}

fn swept(way: &Transform) -> Sweep {
    let x = way.apply_rotation(Vector3::UNIT_X);
    let y = way.apply_rotation(Vector3::UNIT_Y);
    let by = way.apply(Vector3::ZERO);
    Sweep {
        m: [x.x, x.y, y.x, y.y, by.x, by.y],
        turn: x.y.atan2(x.x).to_degrees(),
        flips: x.cross(&y).z < 0.0,
    }
}

fn rigid(way: &Transform) -> bool {
    let x = way.apply_rotation(Vector3::UNIT_X);
    let y = way.apply_rotation(Vector3::UNIT_Y);
    (x.length() - 1.0).abs() < 1e-9 && x.cross(&y).z > 0.0
}

fn placed(entity: &EntityType) -> Option<Vector3> {
    let at = spot(entity)?;
    Some(match entity {
        EntityType::Text(own) => Matrix3::arbitrary_axis(own.normal) * at,
        _ => at,
    })
}

fn claim(
    doc: &CadDocument,
    names: &mut BTreeMap<String, String>,
    name: &str,
    handle: Handle,
) -> Done<()> {
    if names.contains_key(name) {
        return Err(format!("{name} names two entities"));
    }
    let real = u64::from_str_radix(name, 16)
        .ok()
        .filter(|value| *value != handle.value())
        .is_some_and(|value| doc.get_entity(Handle::new(value)).is_some());
    if real {
        return Err(format!(
            "{name} is a handle on the sheet already; name a new item another way"
        ));
    }
    names.insert(name.to_owned(), hex(handle));
    Ok(())
}

fn copied(
    doc: &mut CadDocument,
    op: &SheetOp,
    names: &mut BTreeMap<String, String>,
    way: &Transform,
    fresh: &[String],
) -> Done<()> {
    let all = targets(doc, op, names, Use::Shift)?;
    if !fresh.is_empty() && fresh.len() != all.len() {
        return Err("a copy names one new handle per copied item, or none".to_owned());
    }
    let mut pairs = Vec::with_capacity(all.len());
    for (at, handle) in all.into_iter().enumerate() {
        let mut entity = doc
            .get_entity(handle)
            .cloned()
            .ok_or_else(|| format!("handle {} is not on the sheet", hex(handle)))?;
        bare(&mut entity, doc);
        if let EntityType::Dimension(own) = &mut entity {
            let name = picture(doc, &own.base().block_name, 'D')?;
            own.base_mut().block_name = name;
        }
        if let EntityType::Table(own) = &mut entity {
            own.block_name = picture(doc, &own.block_name, 'T')?;
            own.block_record_handle = doc.block_records.get(&own.block_name).map(|own| own.handle);
        }
        let made = put(doc, entity)?;
        carry(doc, made, way);
        pairs.push((handle, made));
        if let Some(name) = fresh.get(at) {
            claim(doc, names, name, made)?;
        }
    }
    relinked(doc, &pairs);
    bunch::copied(doc, &pairs)
}

fn relinked(doc: &mut CadDocument, pairs: &[(Handle, Handle)]) {
    let twin = |own: Handle| {
        pairs
            .iter()
            .find(|(old, _)| *old == own)
            .map(|(_, new)| *new)
    };
    for (old, new) in pairs {
        let Some(EntityType::Leader(from)) = doc.get_entity(*old) else {
            continue;
        };
        let (kind, words) = (from.creation_type, twin(from.annotation_handle));
        let Some(words) = words.filter(|_| !from.annotation_handle.is_null()) else {
            continue;
        };
        if let Some(EntityType::Leader(own)) = doc.get_entity_mut(*new) {
            own.annotation_handle = words;
            own.creation_type = kind;
        }
    }
}
