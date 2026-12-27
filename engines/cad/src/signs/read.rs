use arc_design::{KINDS, Node, Value};
use arc_solid::Pose;

use super::draw::SIGNS;
use super::joint::{Joint, Place, WELDS};
use super::lean::{Kind, Lean, lean};
use super::place::spread;
use super::site::Site;
use crate::holes::charts;
use crate::steer::Steer;

const KEYS: &str = "datum, tolerance, ra, rz, weld, centre, taper, slope, edge, target or text";
const MOST_FACES: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tier {
    pub(crate) value: String,
    pub(crate) round: bool,
    pub(crate) material: Option<char>,
    pub(crate) zone: Option<String>,
    pub(crate) to: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) enum Look {
    Datum(String),
    Gauge {
        sign: usize,
        value: String,
        round: bool,
        material: Option<char>,
        zone: Option<String>,
        to: Vec<String>,
        all_around: bool,
        lower: Option<Tier>,
    },
    Finish {
        text: String,
        machined: Option<bool>,
        around: bool,
        process: String,
    },
    Weld(Joint),
    Centre {
        text: String,
        keep: Option<bool>,
    },
    Lean(Lean),
    Edge(Vec<String>),
    Target {
        name: String,
        size: String,
    },
    Tag(String),
    Text(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Mark {
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) site: Site,
    pub(crate) also: Vec<Site>,
    pub(crate) look: Look,
    pub(crate) axis: bool,
    pub(crate) steer: Steer,
}

pub(super) fn shown(value: &Value) -> String {
    match value {
        Value::Text(text) => text.clone(),
        Value::Number(q) if q.dims != [0; 5] => {
            let (number, unit) = q.shown();
            if unit == "mm" {
                number
            } else {
                format!("{number}{unit}")
            }
        }
        other => other.to_string(),
    }
}

fn list(value: &Value) -> Vec<String> {
    match value {
        Value::List(items) => items.iter().map(shown).collect(),
        one => vec![shown(one)],
    }
}

fn parse_material(raw: Option<&str>) -> Result<Option<char>, String> {
    match raw {
        None => Ok(None),
        Some("most") => Ok(Some('M')),
        Some("least") => Ok(Some('L')),
        Some(other) => Err(format!("material is \"most\" or \"least\", not `{other}`")),
    }
}

fn parse_zone(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let upper = raw.trim().to_ascii_uppercase();
    match upper.as_str() {
        "P" | "F" | "T" | "U" | "UZ" | "CZ" => Ok(Some(upper)),
        _ => Err(format!(
            "zone modifier is P, F, T, U, UZ, or CZ, not `{raw}`"
        )),
    }
}

pub(super) fn datum_parts(raw: &str) -> Result<Vec<(String, Option<char>)>, String> {
    let mut out = Vec::new();
    for piece in raw.split('-') {
        let piece = piece.trim();
        if piece.is_empty() {
            return Err(format!("empty datum reference in `{raw}`"));
        }
        if let Some((base, rest)) = piece.split_once('(') {
            let Some(inner) = rest.strip_suffix(')') else {
                return Err(format!("unclosed datum modifier in `{raw}`"));
            };
            let base = base.trim();
            if base.is_empty() {
                return Err(format!("missing datum letter before modifier in `{raw}`"));
            }
            let kind = match inner.trim().to_ascii_uppercase().as_str() {
                "M" => 'M',
                "L" => 'L',
                "S" => 'S',
                other => {
                    return Err(format!(
                        "datum modifier is (M), (L), or (S), not `({other})`"
                    ));
                }
            };
            out.push((base.to_owned(), Some(kind)));
        } else if piece.contains(')') {
            return Err(format!("unexpected ')' in datum reference `{raw}`"));
        } else {
            out.push((piece.to_owned(), None));
        }
    }
    Ok(out)
}

pub(super) fn datum_bases(raw: &str) -> Vec<&str> {
    raw.split('-')
        .filter_map(|piece| {
            let trimmed = piece.trim();
            let base = trimmed
                .split_once('(')
                .map_or(trimmed, |(letter, _)| letter.trim());
            (!base.is_empty()).then_some(base)
        })
        .collect()
}

fn parse_to(value: Option<&Value>) -> Result<Vec<String>, String> {
    let items = value.map(list).unwrap_or_default();
    for item in &items {
        let _ = datum_parts(item)?;
    }
    Ok(items)
}

fn parse_tier(value: &Value) -> Result<(Tier, Option<bool>), String> {
    let field = |name: &str| value.field(name).cloned();
    let text = |name: &str| field(name).as_ref().map(shown);
    let flag = |name: &str| value.field(name).and_then(Value::flag);
    let Some(number) = text("value") else {
        return Err("a lower tolerance tier needs a value, such as value = 0.05 mm".to_owned());
    };
    let zone = parse_zone(text("zone").or_else(|| text("modifier")).as_deref())?;
    let material = parse_material(text("material").as_deref())?;
    let to = parse_to(value.field("to"))?;
    let explicit = flag("round");
    Ok((
        Tier {
            value: number,
            round: explicit == Some(true),
            material,
            zone,
            to,
        },
        explicit,
    ))
}

pub(crate) fn surface(field: &dyn Fn(&str) -> Option<Value>) -> Option<Look> {
    let text = ["ra", "rz"]
        .iter()
        .filter_map(|name| Some(format!("R{} {}", name.get(1..)?, shown(&field(name)?))))
        .collect::<Vec<_>>()
        .join(", ");
    (!text.is_empty()).then(|| Look::Finish {
        text,
        machined: field("machined").as_ref().and_then(Value::flag),
        around: field("around").as_ref().and_then(Value::flag) == Some(true),
        process: field("process").as_ref().map_or_else(String::new, shown),
    })
}

pub(super) fn look(value: &Value) -> Result<Look, String> {
    let field = |name: &str| value.field(name).cloned();
    let text = |name: &str| field(name).as_ref().map(shown);
    let flag = |name: &str| value.field(name).and_then(Value::flag);
    if let Some(letter) = text("datum") {
        return Ok(Look::Datum(letter));
    }
    if let Some(wanted) = text("tolerance") {
        let Some(sign) = SIGNS.iter().position(|sign| sign.name == wanted) else {
            let known: Vec<&str> = SIGNS.iter().map(|sign| sign.name).collect();
            return Err(format!(
                "there is no tolerance `{wanted}`; use {}",
                known.join(", ")
            ));
        };
        let Some(number) = text("value") else {
            return Err("a tolerance needs a value, such as value = 0.02 mm".to_owned());
        };
        let to = parse_to(value.field("to"))?;
        let needs = SIGNS.get(sign).is_some_and(|sign| sign.datum);
        if needs && to.is_empty() {
            return Err(format!("`{wanted}` needs a datum, such as to = \"A\""));
        }
        let material = parse_material(text("material").as_deref())?;
        let zone = parse_zone(text("zone").or_else(|| text("modifier")).as_deref())?;
        let round = flag("round") == Some(true);
        let all_around = flag("all_around") == Some(true);
        let lower = value
            .field("lower")
            .or_else(|| value.field("second"))
            .map(|item| {
                let (mut tier, explicit) = parse_tier(item)?;
                tier.round = explicit.unwrap_or(round);
                Ok::<_, String>(tier)
            })
            .transpose()?;
        return Ok(Look::Gauge {
            sign,
            value: number,
            round,
            material,
            zone,
            to,
            all_around,
            lower,
        });
    }
    if let Some(found) = surface(&field) {
        return Ok(found);
    }
    if let Some(wanted) = text("weld") {
        let Some(kind) = WELDS.iter().position(|known| **known == wanted) else {
            return Err(format!(
                "there is no weld `{wanted}`; use {}",
                WELDS.join(", ")
            ));
        };
        return Ok(Look::Weld(Joint {
            kind,
            size: text("size").unwrap_or_default(),
            length: text("length").unwrap_or_default(),
            process: text("process").unwrap_or_default(),
            place: match (flag("both"), flag("other")) {
                (Some(true), _) => Place::Both,
                (_, Some(true)) => Place::Far,
                _ => Place::Near,
            },
            around: flag("around") == Some(true),
            site: flag("site") == Some(true),
        }));
    }
    if let Some(text) = text("centre") {
        return Ok(Look::Centre {
            text,
            keep: flag("keep"),
        });
    }
    text("text")
        .map(Look::Text)
        .ok_or_else(|| format!("a mark needs one of {KEYS}"))
}

fn dressed(
    node: &Node,
    pose: &Pose,
    face: &str,
    site: Site,
    value: &Value,
) -> Result<(Site, Look), String> {
    let bent = |name: &str| value.field(name);
    if let Some(given) = bent("edge") {
        let meets = value.field("meets").and_then(Value::text);
        let meets = meets.ok_or_else(|| {
            "an edge is where two faces meet; add meets = \"end\" for the second one".to_owned()
        })?;
        let meets = meets.rsplit('.').next().unwrap_or(meets);
        let other = Site::new(node, pose, meets)
            .ok_or_else(|| format!("`{}` has no face `{meets}`", node.path))?;
        let site = site
            .met(&other)
            .ok_or_else(|| format!("`{face}` and `{meets}` share no edge"))?;
        return Ok((site, Look::Edge(spread(given)?)));
    }
    if let Some(given) = bent("target") {
        let size = bent("size").map(shown).unwrap_or_default();
        let name = shown(given);
        return Ok((site.dotted(value.field("at"))?, Look::Target { name, size }));
    }
    for kind in Kind::ALL {
        if let Some(given) = bent(kind.word()) {
            let found = lean(&site, given, kind)?;
            return Ok((site, Look::Lean(found)));
        }
    }
    let look = look(value)?;
    Ok((site, look))
}

fn faces_to_name(node: &Node, inner: &str, face: &str) -> String {
    let faces = |of: &Node, under: &str| -> Vec<String> {
        let kind = KINDS.iter().find(|kind| kind.name == of.of);
        kind.into_iter()
            .flat_map(|kind| kind.faces.iter())
            .map(|own| format!("`{under}{own}`"))
            .collect()
    };
    let lead = if inner.is_empty() {
        String::new()
    } else {
        format!("{inner}.")
    };
    if let Some(child) = node.nodes.iter().find(|child| child.name == face) {
        let own = faces(child, &format!("{lead}{face}."));
        if !own.is_empty() {
            return format!("`{face}` is a solid, and its faces are {}", own.join(", "));
        }
    }
    let mut known = faces(node, &lead);
    for child in &node.nodes {
        known.extend(faces(child, &format!("{lead}{}.", child.name)));
    }
    if known.is_empty() {
        return "name a solid and its face, such as face = \"body.side\"".to_owned();
    }
    let more = known.len().saturating_sub(MOST_FACES);
    known.truncate(MOST_FACES);
    let rest = if more == 0 {
        String::new()
    } else {
        format!(" and {more} more")
    };
    format!("the faces here are {}{rest}", known.join(", "))
}

fn resolve_site<'n>(
    root: &'n Node,
    pose: &Pose,
    raw: &str,
) -> Result<(&'n Node, Pose, String, Site), String> {
    let (inner, face) = raw.rsplit_once('.').unwrap_or(("", raw));
    let mut node = root;
    let mut placed = *pose;
    for name in inner.split('.').filter(|name| !name.is_empty()) {
        let next = node.nodes.iter().find(|child| child.name == name);
        node = next.ok_or_else(|| format!("`{}` has no `{name}`", node.path))?;
        placed = placed.then(node.poses.first().unwrap_or(&Pose::default()));
    }
    let site = Site::new(node, &placed, face).ok_or_else(|| {
        format!(
            "`{}` has no face `{face}` to mark; {}",
            node.path,
            faces_to_name(node, inner, face)
        )
    })?;
    Ok((node, placed, face.to_owned(), site))
}

fn one(node: &Node, pose: &Pose, value: &Value) -> Result<Mark, String> {
    let extra_faces: Option<Vec<&str>> = match value.field("faces") {
        Some(Value::List(items)) => {
            if items.is_empty() {
                return Err("`faces` needs at least one face name".to_owned());
            }
            let mut names = Vec::with_capacity(items.len());
            for item in items {
                let text = item
                    .text()
                    .ok_or_else(|| "`faces` takes face names as text".to_owned())?;
                names.push(text);
            }
            Some(names)
        }
        Some(Value::Text(one)) => Some(vec![one.as_str()]),
        Some(_) => return Err("`faces` takes a list of face names".to_owned()),
        None => None,
    };
    let (first_face, rest_faces): (&str, &[&str]) = match &extra_faces {
        Some(list) => match list.split_first() {
            Some((first, rest)) => (first, rest),
            None => return Err("`faces` needs at least one face name".to_owned()),
        },
        None => (
            value.field("face").and_then(Value::text).unwrap_or("side"),
            &[],
        ),
    };
    let (target_node, target_pose, face, site) = resolve_site(node, pose, first_face)?;
    let (site, look) = dressed(target_node, &target_pose, &face, site, value)?;
    if !rest_faces.is_empty() && !matches!(look, Look::Finish { .. }) {
        return Err(
            "`faces` with multiple targets is supported on ra or rz roughness marks".to_owned(),
        );
    }
    let mut also = Vec::with_capacity(rest_faces.len());
    let mut names = vec![format!("{}.{face}", target_node.path)];
    for raw in rest_faces {
        let (other_node, _, other_face, other_site) = resolve_site(node, pose, raw)?;
        names.push(format!("{}.{other_face}", other_node.path));
        also.push(other_site);
    }
    let label = names.join(", ");
    let derived = match &look {
        Look::Datum(_) => site.round(),
        Look::Gauge { sign, .. } => SIGNS
            .get(*sign)
            .is_some_and(|sign| matches!(sign.name, "position" | "concentricity" | "symmetry")),
        _ => false,
    };
    let steer = Steer::read(value)?;
    let asked = value.field("axis").and_then(Value::flag);
    Ok(Mark {
        path: target_node.path.clone(),
        name: label,
        axis: asked.unwrap_or(derived) && site.round(),
        site,
        also,
        look,
        steer,
    })
}

fn walk(
    (node, pose): (&Node, &Pose),
    inner: Option<bool>,
    out: &mut Vec<Mark>,
    wrong: &mut Vec<String>,
) {
    let items = match node.hint("cad", "marks") {
        Some(Value::List(items)) => items.as_slice(),
        Some(one) => std::slice::from_ref(one),
        None => &[],
    };
    for value in items {
        match one(node, pose, value) {
            Ok(mark) if inner == Some(true) && !matches!(mark.look, Look::Weld { .. }) => {}
            Ok(mark) => out.push(mark),
            Err(message) => wrong.push(format!("{}.cad.marks: {message}", node.path)),
        }
    }
    for child in &node.nodes {
        if let Some(at) = child.poses.first() {
            let inner = inner.map(|inner| inner || !child.solid);
            walk((child, &pose.then(at)), inner, out, wrong);
        }
    }
}

pub(crate) fn read(root: &Node, bodies: usize) -> (Vec<Mark>, Vec<String>) {
    let (mut out, mut wrong) = (Vec::new(), Vec::new());
    walk(
        (root, &Pose::default()),
        (bodies > 1).then_some(false),
        &mut out,
        &mut wrong,
    );
    for hole in charts(root, &mut wrong).into_iter().flatten() {
        out.push(Mark {
            path: root.path.clone(),
            name: format!("hole {}", hole.name),
            site: Site::Ring {
                pose: hole.pose,
                a: (0.0, hole.r),
                b: (1.0, hole.r),
                out: (0.0, 1.0),
            },
            look: Look::Tag(hole.name),
            also: Vec::new(),
            axis: false,
            steer: Steer::default(),
        });
    }
    let mut letters: Vec<&str> = Vec::new();
    for mark in &out {
        let Look::Datum(letter) = &mark.look else {
            continue;
        };
        if letters.contains(&letter.as_str()) {
            wrong.push(format!("datum {letter} is given twice"));
        }
        letters.push(letter);
    }
    for mark in &out {
        let to = match &mark.look {
            Look::Gauge { to, lower, .. } => {
                let mut all = to.clone();
                if let Some(tier) = lower {
                    all.extend(tier.to.iter().cloned());
                }
                all
            }
            Look::Target { name, .. } => {
                vec![
                    name.trim_end_matches(|c: char| c.is_ascii_digit())
                        .to_owned(),
                ]
            }
            _ => continue,
        };
        for letter in to.iter().flat_map(|item| datum_bases(item)) {
            if !letters.contains(&letter) {
                wrong.push(format!(
                    "{} points to datum {letter}, which no mark gives",
                    mark.name
                ));
            }
        }
    }
    wrong.extend(super::gdt::notes(root));
    (out, wrong)
}

#[cfg(test)]
#[path = "read.test.rs"]
mod tests;
