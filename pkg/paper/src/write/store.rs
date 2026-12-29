use arc_paper_design::Value;
use arc_paper_syntax::store::intern;
use serde::{Deserialize, Deserializer};

use crate::check::Told;
pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::grid::Grid;
pub(crate) use crate::ink::paper::{Item, Lead, Sign, Tag, Words};

#[derive(Deserialize)]
struct KeptTag {
    name: String,
    words: Words,
}

#[derive(Deserialize)]
struct KeptSign {
    name: String,
    at: P2,
    turn: f64,
    parts: Vec<Item>,
    tags: Vec<Tag>,
    leads: Vec<Lead>,
    code: Option<String>,
    #[serde(default)]
    grid: Option<Grid>,
    #[serde(default)]
    layer: Option<String>,
}

#[derive(Deserialize)]
struct KeptTold {
    kind: String,
    name: String,
    facts: Vec<(String, Value)>,
}

impl<'de> Deserialize<'de> for Tag {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let kept = KeptTag::deserialize(from)?;
        Ok(Self {
            name: intern(kept.name),
            words: kept.words,
        })
    }
}

impl<'de> Deserialize<'de> for Sign {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let kept = KeptSign::deserialize(from)?;
        Ok(Self {
            name: intern(kept.name),
            at: kept.at,
            turn: kept.turn,
            parts: kept.parts,
            tags: kept.tags,
            leads: kept.leads,
            code: kept.code,
            grid: kept.grid,
            layer: kept.layer,
        })
    }
}

impl<'de> Deserialize<'de> for Told {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let kept = KeptTold::deserialize(from)?;
        let facts = kept.facts.into_iter();
        Ok(Self {
            kind: intern(kept.kind),
            name: kept.name,
            facts: facts.map(|(name, value)| (intern(name), value)).collect(),
        })
    }
}
