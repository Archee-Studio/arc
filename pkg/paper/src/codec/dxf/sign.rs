use acadrust::entities::attribute_definition::HorizontalAlignment;
use acadrust::entities::{
    AttributeDefinition, AttributeEntity, Insert, LeaderCreationType, Tolerance,
};
use acadrust::{EntityType, Handle, Vector3};

use crate::codec::dxf::setup::{STYLE, block};
use crate::codec::dxf::{Made, Writer, coded};
pub(crate) use crate::ink::flat::Ink;
pub(crate) use crate::ink::paper::{Anchor, Sign, TEXT, TITLE};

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

impl Writer {
    fn shape(&mut self, sign: &Sign) -> Made<String> {
        let found = self.kept.iter().find(|(name, parts)| {
            name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_') == sign.name
                && *parts == sign.parts
        });
        if let Some((name, _)) = found {
            return Ok(name.clone());
        }
        let same = self
            .kept
            .iter()
            .filter(|(name, _)| name.starts_with(sign.name))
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
            made.oblique_angle = self.look.lean;
            self.put(EntityType::AttributeDefinition(made), tag.words.ink, owner)?;
        }
        self.steer.layer = prev_layer;
        self.size = size;
        self.kept.push((name.clone(), sign.parts.clone()));
        Ok(name)
    }

    pub(crate) fn sign(&mut self, sign: &Sign, owner: Option<Handle>) -> Made<()> {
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
                let middle = sign.at.shift(0.0, crate::layout::signs::CELL / 2.0);
                let mut made = Tolerance::new_full(
                    self.v3(middle),
                    code.clone(),
                    Vector3::new(1.0, 0.0, 0.0),
                    STYLE,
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
                    value.oblique_angle = self.look.lean;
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
