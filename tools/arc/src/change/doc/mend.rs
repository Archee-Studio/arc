use acadrust::entities::EntityType;
use acadrust::{CadDocument, Handle, Vector3};
use arc_geom::sheet::ops::{Act, Replacement, SetDim, SetNote};

use crate::change::facts::ends;
use crate::change::text::tell::{NEAR, follow, on};

fn turned(old: &EntityType, new: &EntityType, at: Vector3) -> Option<Vector3> {
    let round = |own: &EntityType| match own {
        EntityType::Circle(own) => Some((own.center, own.radius)),
        EntityType::Arc(own) => Some((own.center, own.radius)),
        _ => None,
    };
    let ((was, r), (now, next)) = round(old).zip(round(new))?;
    (r > NEAR).then(|| now + (at - was) * (next / r))
}

fn place(old: &CadDocument, new: &CadDocument, owner: Handle, at: Vector3) -> Option<[f64; 2]> {
    let mut found: Option<Vector3> = None;
    for was in old.entities() {
        if was.common().owner_handle != owner || !on(was, at) {
            continue;
        }
        let Some(now) = new.get_entity(was.common().handle) else {
            continue;
        };
        let to = follow(was, now, at).or_else(|| turned(was, now, at))?;
        if found.is_some_and(|own| own.distance(&to) > NEAR) {
            return None;
        }
        found = Some(to);
    }
    let to = found.filter(|to| to.distance(&at) > NEAR)?;
    let short = |own: f64| (own * 1e6).round() / 1e6;
    Some([short(to.x), short(to.y)])
}

pub(in crate::change) fn mend(
    old: &CadDocument,
    new: &CadDocument,
    handle: &str,
) -> Option<String> {
    let own = Handle::new(u64::from_str_radix(handle, 16).ok()?);
    let entity = new.get_entity(own)?;
    let owner = entity.common().owner_handle;
    let change = match entity {
        EntityType::Dimension(size) => {
            let (a, b) = ends(size)?;
            let (from, to) = (place(old, new, owner, a), place(old, new, owner, b));
            if from.is_none() && to.is_none() {
                return None;
            }
            Replacement::SetDim(SetDim {
                from,
                to,
                ..SetDim::default()
            })
        }
        EntityType::Leader(leader) => Replacement::SetNote(SetNote {
            index: Some(0),
            to: Some(place(old, new, owner, *leader.vertices.first()?)?),
            ..SetNote::default()
        }),
        _ => return None,
    };
    let act = serde_json::to_string(&Act::Replace(change)).ok()?;
    let rest = act.strip_prefix('{')?;
    Some(format!("{{\"handles\":[\"{handle}\"],{rest}"))
}
