mod count;
mod marks;
mod meta;

use std::path::Path;

use acadrust::objects::ObjectType;
use acadrust::types::Vector3;
use acadrust::{CadDocument, EntityType, Handle};
use arc_cad::P2;
use serde::Serialize;

use crate::ink::{open, plain};
use crate::page::{short, spot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    Texts,
    Dims,
    Balloons,
    Layers,
    Extents,
    Blocks,
    Attribs,
    Xdata,
    Audit,
}

impl Probe {
    pub const WORDS: [(&'static str, Self); 9] = [
        ("texts", Self::Texts),
        ("dims", Self::Dims),
        ("balloons", Self::Balloons),
        ("layers", Self::Layers),
        ("extents", Self::Extents),
        ("blocks", Self::Blocks),
        ("attribs", Self::Attribs),
        ("xdata", Self::Xdata),
        ("audit", Self::Audit),
    ];

    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        let found = Self::WORDS.iter().find(|(own, _)| *own == word);
        found.map(|(_, probe)| *probe)
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Entry {
    pub name: String,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stated: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fits: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub high: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub away: Option<f64>,
    #[serde(skip)]
    pub shown: String,
}

pub(crate) struct Space {
    pub(crate) record: Handle,
    pub(crate) name: String,
    pub(crate) paper: Option<[f64; 2]>,
}

pub(crate) struct Sheet<'d> {
    pub(crate) doc: &'d CadDocument,
    pub(crate) spaces: Vec<Space>,
}

pub(crate) fn tidy(value: f64) -> f64 {
    let value = (value * 1e3).round() / 1e3;
    if value == 0.0 { 0.0 } else { value }
}

pub(crate) fn pair(p: P2) -> [f64; 2] {
    [tidy(p.x), tidy(p.y)]
}

pub(crate) fn flat(p: Vector3) -> P2 {
    P2::new(p.x, p.y)
}

pub(crate) fn hex(handle: Handle) -> String {
    format!("{:X}", handle.value())
}

impl<'d> Sheet<'d> {
    fn new(doc: &'d CadDocument) -> Self {
        let layouts: Vec<&acadrust::objects::Layout> = doc
            .objects
            .values()
            .filter_map(|own| match own {
                ObjectType::Layout(layout) => Some(layout),
                _ => None,
            })
            .collect();
        let mut spaces: Vec<Space> = doc
            .block_records
            .iter()
            .filter(|own| {
                let name = own.name.to_ascii_lowercase();
                name.starts_with("*model_space") || name.starts_with("*paper_space")
            })
            .map(|own| {
                let layout = layouts.iter().find(|one| one.block_record == own.handle);
                let model = own.name.eq_ignore_ascii_case("*model_space");
                let name = layout.map_or_else(
                    || {
                        if model {
                            "Model".to_owned()
                        } else {
                            own.name.clone()
                        }
                    },
                    |one| one.name.clone(),
                );
                let paper = layout
                    .filter(|one| !model && one.paper_width > 0.0 && one.paper_height > 0.0)
                    .map(|one| [tidy(one.paper_width), tidy(one.paper_height)]);
                Space {
                    record: own.handle,
                    name,
                    paper,
                }
            })
            .collect();
        spaces.sort_by_key(|own| !own.name.eq_ignore_ascii_case("model"));
        Self { doc, spaces }
    }

    pub(crate) fn space(&self, entity: &EntityType) -> Option<&Space> {
        let owner = entity.common().owner_handle;
        self.spaces.iter().find(|own| own.record == owner)
    }

    pub(crate) fn shown(&self) -> impl Iterator<Item = (&'d EntityType, &Space)> + '_ {
        self.doc.entities().filter_map(|entity| {
            if entity.common().invisible {
                return None;
            }
            self.space(entity).map(|space| (entity, space))
        })
    }

    fn texts(&self) -> Vec<Entry> {
        let mut out = Vec::new();
        for (entity, space) in self.shown() {
            let mut put = |text: &str, at: Vector3, height: f64, layer: &str| {
                let text = plain(text);
                if text.is_empty() {
                    return;
                }
                out.push(Entry {
                    name: format!("text{}", out.len() + 1),
                    kind: "text",
                    text: Some(text),
                    at: Some(pair(flat(at))),
                    height: Some(tidy(height)),
                    layer: Some(layer.to_owned()),
                    layout: Some(space.name.clone()),
                    handle: Some(hex(entity.common().handle)),
                    ..Entry::default()
                });
            };
            let layer = entity.common().layer.as_str();
            match entity {
                EntityType::Text(own) => put(
                    &own.value,
                    own.alignment_point.unwrap_or(own.insertion_point),
                    own.height,
                    layer,
                ),
                EntityType::MText(own) => put(&own.value, own.insertion_point, own.height, layer),
                EntityType::Insert(own) => {
                    for field in &own.attributes {
                        put(&field.value, field.insertion_point, field.height, layer);
                    }
                }
                _ => {}
            }
        }
        for entry in &mut out {
            let text = entry.text.as_deref().unwrap_or("").replace('\n', " / ");
            let at = entry
                .at
                .map_or_else(String::new, |[x, y]| spot(P2::new(x, y)));
            entry.shown = format!(
                "{}  \"{text}\" at {at}, h {}, layer {}, {}, #{}",
                entry.name,
                entry.height.unwrap_or(0.0),
                entry.layer.as_deref().unwrap_or(""),
                entry.layout.as_deref().unwrap_or(""),
                entry.handle.as_deref().unwrap_or("")
            );
        }
        out
    }

    fn head(&self, probe: Probe, rows: &[Entry]) -> Entry {
        let count = rows.len();
        let word = match probe {
            Probe::Texts => "texts",
            Probe::Dims => "dimensions",
            Probe::Balloons => "balloons",
            Probe::Layers => "layers",
            Probe::Extents => "layouts",
            Probe::Blocks => "blocks",
            Probe::Attribs => "attribs",
            Probe::Xdata => "xdata entries",
            Probe::Audit => "audit rows",
        };
        let units = count::units(self.doc.header.insertion_units);
        let more = match probe {
            Probe::Balloons => marks::gaps(rows),
            Probe::Dims => marks::tight(rows),
            Probe::Blocks => meta::blocks_summary(rows),
            Probe::Xdata => meta::xdata_summary(rows),
            Probe::Audit => meta::audit_summary(rows),
            _ => String::new(),
        };
        Entry {
            name: "sheet".to_owned(),
            kind: "sheet",
            count: Some(count),
            shown: format!(
                "{count} {word}{more}; places are drawing units ({units}) as stored in the file"
            ),
            ..Entry::default()
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Near {
    at: P2,
    reach: Option<f64>,
}

fn near(text: &str) -> Result<Near, String> {
    let numbers: Option<Vec<f64>> = text
        .split(',')
        .map(|part| part.trim().parse::<f64>().ok().filter(|n| n.is_finite()))
        .collect();
    match numbers.as_deref() {
        Some([x, y]) => Ok(Near {
            at: P2::new(*x, *y),
            reach: None,
        }),
        Some([x, y, r]) if *r > 0.0 => Ok(Near {
            at: P2::new(*x, *y),
            reach: Some(*r),
        }),
        _ => Err(format!(
            "`{text}` is no place\n    fix: write texts@400,3000 or texts@400,3000,50 for all within 50 drawing units\n"
        )),
    }
}

fn spots(entry: &Entry) -> impl Iterator<Item = P2> + '_ {
    let own = entry.at.iter().chain(&entry.points);
    own.map(|[x, y]| P2::new(*x, *y))
}

fn around(rows: Vec<Entry>, place: Near) -> Vec<Entry> {
    let all: Vec<P2> = rows.iter().flat_map(spots).collect();
    let low = all.iter().fold(P2::new(f64::MAX, f64::MAX), |a, p| {
        P2::new(a.x.min(p.x), a.y.min(p.y))
    });
    let high = all.iter().fold(P2::new(f64::MIN, f64::MIN), |a, p| {
        P2::new(a.x.max(p.x), a.y.max(p.y))
    });
    let reach = place.reach.unwrap_or_else(|| 0.05 * low.to(high).max(1.0));
    let mut kept: Vec<Entry> = rows
        .into_iter()
        .filter_map(|mut entry| {
            let far = spots(&entry)
                .map(|p| p.to(place.at))
                .fold(f64::INFINITY, f64::min);
            if far > reach {
                return None;
            }
            entry.away = Some(tidy(far));
            entry.shown = format!("{}  ({} away)", entry.shown, short(far));
            Some(entry)
        })
        .collect();
    kept.sort_by(|a, b| a.away.unwrap_or(0.0).total_cmp(&b.away.unwrap_or(0.0)));
    kept
}

pub fn ask(path: &Path, about: &str) -> Option<Result<Vec<Entry>, String>> {
    let (word, place) = about
        .split_once('@')
        .map_or((about, None), |(w, p)| (w, Some(p)));
    let probe = Probe::of(word)?;
    Some(answer(path, probe, place))
}

fn answer(path: &Path, probe: Probe, place: Option<&str>) -> Result<Vec<Entry>, String> {
    let place = place.map(near).transpose()?;
    let doc = open(path).map_err(|err| format!("{err}\n    fix: give a DXF or DWG drawing\n"))?;
    let sheet = Sheet::new(&doc);
    let rows = match probe {
        Probe::Texts => sheet.texts(),
        Probe::Dims => marks::dims(&sheet),
        Probe::Balloons => marks::balloons(&sheet),
        Probe::Layers => count::layers(&sheet),
        Probe::Extents => count::extents(&sheet),
        Probe::Blocks => meta::blocks(&sheet),
        Probe::Attribs => meta::attribs(&sheet),
        Probe::Xdata => meta::xdata(&sheet),
        Probe::Audit => meta::audit(&sheet),
    };
    let rows = match place {
        Some(place) => around(rows, place),
        None => rows,
    };
    let mut out = vec![sheet.head(probe, &rows)];
    out.extend(rows);
    Ok(out)
}
