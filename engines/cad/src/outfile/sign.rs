use acadrust::entities::attribute_definition::HorizontalAlignment;
use acadrust::entities::{
    AttributeDefinition, AttributeEntity, Insert, LeaderCreationType, Tolerance,
};
use acadrust::{EntityType, Handle, Vector3};

use super::setup::{STYLE, block};
use super::{Kept, Made, Writer, coded};
use crate::flat::Ink;
use crate::paper::{Anchor, Sign, TEXT, TITLE};

const fn along(anchor: Anchor) -> HorizontalAlignment {
    match anchor {
        Anchor::Left => HorizontalAlignment::Left,
        Anchor::Middle => HorizontalAlignment::Center,
        Anchor::Right => HorizontalAlignment::Right,
    }
}

fn prompt(tag: &str) -> String {
    let mut text = tag.replace('_', " ").to_lowercase();
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    text
}

pub(super) fn same_base(name: &str, base: &str) -> bool {
    name == base
        || name
            .strip_prefix(base)
            .and_then(|rest| rest.strip_prefix('_'))
            .is_some_and(|digits| !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
}

fn same_line(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

impl Writer {
    fn shape(&mut self, sign: &Sign) -> Made<String> {
        let found = self
            .kept
            .iter()
            .filter(|own| same_base(&own.name, sign.name) && same_line(own.line, self.line))
            .find(|own| own.parts == sign.parts);
        if let Some(own) = found {
            return Ok(own.name.clone());
        }
        let same = self
            .kept
            .iter()
            .filter(|own| same_base(&own.name, sign.name))
            .count();
        let name = if same == 0 {
            sign.name.to_owned()
        } else {
            format!("{}_{}", sign.name, same + 1)
        };
        let owner = Some(block(&mut self.doc, &name)?);
        let size = std::mem::replace(&mut self.size, 1.0);
        let prev_layer = self.steer.layer.take();
        for part in &sign.parts {
            self.item(part, owner)?;
        }
        for tag in &sign.tags {
            let mut made = AttributeDefinition::new(
                tag.name.to_owned(),
                prompt(tag.name),
                coded(&tag.words.text),
            );
            made.insertion_point = self.v3(tag.start());
            made.alignment_point = self.v3(tag.words.at);
            made.horizontal_alignment = along(tag.words.anchor);
            made.height = tag.words.height;
            STYLE.clone_into(&mut made.text_style);
            self.put(EntityType::AttributeDefinition(made), tag.words.ink, owner)?;
        }
        self.steer.layer = prev_layer;
        self.size = size;
        self.kept.push(Kept {
            name: name.clone(),
            parts: sign.parts.clone(),
            line: self.line,
        });
        Ok(name)
    }

    pub(super) fn sign(&mut self, sign: &Sign, owner: Option<Handle>) -> Made<()> {
        if let Some(grid) = &sign.grid {
            return self.table(grid, (sign.at, &sign.parts), owner);
        }
        let next = sign.layer.clone().or_else(|| self.steer.layer.clone());
        let prev = std::mem::replace(&mut self.steer.layer, next);
        let res = self.sign_inner(sign, owner);
        self.steer.layer = prev;
        res
    }

    fn sign_inner(&mut self, sign: &Sign, owner: Option<Handle>) -> Made<()> {
        let (handle, kind) = match &sign.code {
            Some(code) => {
                let middle = sign.at.shift(0.0, super::super::signs::CELL / 2.0);
                let mut made = Tolerance::new_full(
                    self.v3(middle),
                    code.clone(),
                    Vector3::new(1.0, 0.0, 0.0),
                    self.style.as_str(),
                );
                made.text_height = TEXT * self.size;
                let entity = EntityType::Tolerance(made);
                let handle = self.put(entity, Ink::Dim, owner)?;
                (handle, LeaderCreationType::WithTolerance)
            }
            None => {
                let name = self.shape(sign)?;
                let mut made = Insert::new(name, self.v3(sign.at))
                    .with_uniform_scale(self.size)
                    .with_rotation(sign.turn);
                for tag in &sign.tags {
                    let mut value =
                        AttributeEntity::new(tag.name.to_owned(), coded(&tag.words.text));
                    let at = tag.start();
                    value.insertion_point = self.v3(at.shift(sign.at.x, sign.at.y));
                    value.alignment_point = self.v3(tag.words.at.shift(sign.at.x, sign.at.y));
                    value.horizontal_alignment = along(tag.words.anchor);
                    value.height = tag.words.height * self.size;
                    value.rotation = tag.words.turn;
                    STYLE.clone_into(&mut value.text_style);
                    self.steer
                        .layer_for(&self.look, tag.words.ink)
                        .clone_into(&mut value.common.layer);
                    made.attributes.push(value);
                }
                let ink = if sign.name == TITLE {
                    Ink::Frame
                } else {
                    Ink::Dim
                };
                let handle = self.put(EntityType::Insert(made), ink, owner)?;
                (handle, LeaderCreationType::WithBlock)
            }
        };
        for lead in &sign.leads {
            self.lead(lead, owner, Some((handle, kind)))?;
        }
        Ok(())
    }
}
