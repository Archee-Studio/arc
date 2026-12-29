use arc_solid::{Box3, V3};
use arc_syntax::store::{intern, whole};
use serde::{Deserialize, Deserializer, Serialize};

use crate::value::{Quantity, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Shift {
    pub name: &'static str,
    pub size: Quantity,
    pub from: V3,
    pub to: V3,
    pub stated: bool,
    pub middle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Even {
    pub from: V3,
    pub to: V3,
    pub middle: V3,
    pub host: Box3,
}

#[derive(Serialize)]
struct Moving<'a> {
    name: &'a str,
    size: &'a Quantity,
    from: V3,
    to: V3,
    stated: bool,
    middle: bool,
}

#[derive(Deserialize)]
struct Moved {
    name: String,
    size: Quantity,
    from: V3,
    to: V3,
    stated: bool,
    middle: bool,
}

impl<'de> Deserialize<'de> for Shift {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let moved = Moved::deserialize(from)?;
        Ok(Self {
            name: intern(moved.name),
            size: moved.size,
            from: moved.from,
            to: moved.to,
            stated: moved.stated,
            middle: moved.middle,
        })
    }
}

impl Serialize for Shift {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if whole() {
            let moving = Moving {
                name: self.name,
                size: &self.size,
                from: self.from,
                to: self.to,
                stated: self.stated,
                middle: self.middle,
            };
            return moving.serialize(serializer);
        }
        let size = Value::Number(self.size.clone());
        serializer.collect_map([(self.name, size)])
    }
}
