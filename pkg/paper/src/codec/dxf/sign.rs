use crate::codec::dxf::doc::{AttDef, Attrib, Common, EntityKind, Handle, TextAlign, Vec3};
use crate::codec::dxf::setup::{STYLE, block};
use crate::codec::dxf::{Made, Writer, coded};
pub(crate) use crate::ink::flat::Ink;
pub(crate) use crate::ink::paper::{Anchor, Sign, TEXT, TITLE};

const LEADER_WITH_TOLERANCE: i16 = 1;
const LEADER_WITH_BLOCK: i16 = 2;

const fn along(anchor: Anchor) -> TextAlign {
    match anchor {
        Anchor::Left => TextAlign::Left,
        Anchor::Middle => TextAlign::Center,
        Anchor::Right => TextAlign::Right,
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
        let owner = Some(block(&mut self.doc, &name));
        let size = std::mem::replace(&mut self.size, 1.0);
        let prev_layer = self.steer.layer.take();
        for part in &sign.parts {
            self.item(part, owner)?;
        }
        for tag in &sign.tags {
            let def = AttDef {
                tag: tag.name.to_owned(),
                prompt: prompt(tag.name),
                value: coded(&tag.words.text),
                insert: self.v3(tag.start()),
                align: self.v3(tag.words.at),
                halign: along(tag.words.anchor),
                height: tag.words.height,
                rotation_rad: tag.words.turn,
                oblique_rad: self.look.lean,
                style: STYLE.to_owned(),
            };
            let _h = self.put(EntityKind::AttDef(def), tag.words.ink, owner);
        }
        self.steer.layer = prev_layer;
        self.size = size;
        self.kept.push((name.clone(), sign.parts.clone()));
        Ok(name)
    }

    pub(crate) fn sign(&mut self, sign: &Sign, owner: Option<Handle>) -> Made<()> {
        if let Some(grid) = &sign.grid {
            self.table(grid, (sign.at, &sign.parts), owner);
            return Ok(());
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
                let entity = EntityKind::Tolerance {
                    insert: self.v3(middle),
                    text: code.clone(),
                    x_dir: Vec3::new(1.0, 0.0, 0.0),
                    dimstyle: STYLE.to_owned(),
                    text_height: TEXT * self.size,
                };
                let handle = self.put(entity, Ink::Dim, owner);
                (handle, LEADER_WITH_TOLERANCE)
            }
            None => {
                let name = self.shape(sign)?;
                let seqend_handle = self.doc.allocate_handle();
                let mut attribs = Vec::with_capacity(sign.tags.len());
                for tag in &sign.tags {
                    let at = tag.start();
                    let common = Common {
                        handle: self.doc.allocate_handle(),
                        paper_space: owner.is_some_and(|o| o == self.doc.handles.paper_block),
                        layer: self.steer.layer_for(&self.look, tag.words.ink).to_owned(),
                        ..Common::default()
                    };
                    attribs.push(Attrib {
                        common,
                        tag: tag.name.to_owned(),
                        value: coded(&tag.words.text),
                        insert: self.v3(at.shift(sign.at.x, sign.at.y)),
                        align: self.v3(tag.words.at.shift(sign.at.x, sign.at.y)),
                        halign: along(tag.words.anchor),
                        height: tag.words.height * self.size,
                        rotation_rad: tag.words.turn,
                        oblique_rad: self.look.lean,
                        style: STYLE.to_owned(),
                    });
                }
                let ink = if sign.name == TITLE {
                    Ink::Frame
                } else {
                    Ink::Dim
                };
                let handle = self.put(
                    EntityKind::Insert {
                        block_name: name,
                        insert: self.v3(sign.at),
                        scale: self.size,
                        rotation_rad: sign.turn,
                        attribs,
                        seqend_handle,
                    },
                    ink,
                    owner,
                );
                if let Some(EntityKind::Insert { attribs, .. }) =
                    self.doc.get_entity_mut(handle).map(|e| &mut e.kind)
                {
                    for att in attribs {
                        att.common.owner = handle;
                    }
                }
                (handle, LEADER_WITH_BLOCK)
            }
        };
        for lead in &sign.leads {
            self.lead(lead, owner, Some((handle, kind)));
        }
        Ok(())
    }
}
