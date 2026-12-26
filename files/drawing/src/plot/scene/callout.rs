use acadrust::entities::MultiLeader;
use acadrust::types::{Color as Ink, Transform};
use arc_geom::sheet::LEADER;
use arc_geom::sheet::{Look, Mark, Placed};

use super::super::lead::{content, words};
use super::Reader;
use super::mark::{color, flipped};

fn tinted(look: &Look, ink: &Ink) -> Look {
    Look {
        color: match ink {
            Ink::ByBlock => look.color.clone(),
            other => color(other),
        },
        ..look.clone()
    }
}

impl Reader<'_> {
    pub(super) fn callout(&mut self, own: &MultiLeader, look: &Look) -> Option<Mark> {
        let still = Transform::identity();
        let mut drawn: Vec<(Look, Mark)> = Vec::new();
        let mut told: Vec<String> = Vec::new();
        let wires = self.painted(|painter| {
            let look = painter.look();
            painter.callout_lines(own, &look, &still);
        });
        let line = tinted(look, &own.line_color);
        drawn.extend(wires.into_iter().map(|mark| (line.clone(), mark)));
        if own.context.has_text_contents {
            let text = self.mtext(&words(self.doc, own));
            told.push(text.text.clone());
            let look = tinted(look, &own.context.text_color);
            drawn.push((look, Mark::Text(text)));
        }
        if own.context.has_block_contents
            && let Some(placed) = self.balloon(own)
        {
            let look = tinted(look, &own.context.block_content_color);
            drawn.push((look.clone(), Mark::Insert(placed)));
            let tags = self.painted(|painter| painter.callout_tags(own, &still));
            told.extend(tags.iter().filter_map(|mark| match mark {
                Mark::Text(own) => Some(own.text.clone()),
                _ => None,
            }));
            drawn.extend(tags.into_iter().map(|mark| (look.clone(), mark)));
        }
        told.retain(|text| !text.trim().is_empty());
        let text = Some(told.join(" ")).filter(|text| !text.is_empty());
        self.boxed(look, drawn, LEADER, (text, None))
    }

    fn balloon(&mut self, own: &MultiLeader) -> Option<Placed> {
        let Some(block) = content(self.doc, own) else {
            self.skip("MULTILEADER block");
            return None;
        };
        let name = block.name.clone();
        self.use_block(&name);
        let held = &own.context;
        let mirror = if flipped(&held.block_content_normal) {
            -1.0
        } else {
            1.0
        };
        let (at, size) = (held.block_content_location, held.block_content_scale);
        Some(Placed {
            block: name,
            at: [mirror * at.x, at.y],
            scale: [mirror * size.x, size.y],
            rotation: mirror * held.block_rotation.to_degrees(),
            attribs: Vec::new(),
            array: None,
        })
    }
}
