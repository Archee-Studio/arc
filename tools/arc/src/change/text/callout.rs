use acadrust::Vector3;
use acadrust::entities::MultiLeader;
use acadrust::entities::multileader::{TextAlignmentType, TextAttachmentPointType as Place};

const TINY: f64 = 1e-9;

pub(in crate::change) struct Held {
    block: f64,
    own: f64,
}

impl Held {
    pub(in crate::change) const fn of(own: &MultiLeader) -> Self {
        Self {
            block: own.context.block_rotation,
            own: own.block_rotation,
        }
    }

    pub(in crate::change) fn keep_readable(self, own: &mut MultiLeader) {
        own.block_rotation = self.own;
        let held = &mut own.context;
        held.block_rotation = self.block;
        let (sin, cos) = held.text_rotation.sin_cos();
        if cos < -TINY || (cos.abs() <= TINY && sin < 0.0) {
            held.text_rotation = (-sin).atan2(-cos);
            held.text_attachment_point = across(held.text_attachment_point);
            held.text_alignment = aligned(held.text_alignment);
            own.text_alignment = aligned(own.text_alignment);
        } else {
            held.text_attachment_point = over(held.text_attachment_point);
        }
        let (sin, cos) = held.text_rotation.sin_cos();
        held.text_direction = Vector3::new(cos, sin, 0.0);
    }
}

const fn across(place: Place) -> Place {
    match place {
        Place::TopLeft => Place::TopRight,
        Place::TopRight => Place::TopLeft,
        Place::MiddleLeft => Place::MiddleRight,
        Place::MiddleRight => Place::MiddleLeft,
        Place::BottomLeft => Place::BottomRight,
        Place::BottomRight => Place::BottomLeft,
        middle => middle,
    }
}

const fn over(place: Place) -> Place {
    match place {
        Place::TopLeft => Place::BottomLeft,
        Place::TopCenter => Place::BottomCenter,
        Place::TopRight => Place::BottomRight,
        Place::BottomLeft => Place::TopLeft,
        Place::BottomCenter => Place::TopCenter,
        Place::BottomRight => Place::TopRight,
        middle => middle,
    }
}

const fn aligned(own: TextAlignmentType) -> TextAlignmentType {
    match own {
        TextAlignmentType::Left => TextAlignmentType::Right,
        TextAlignmentType::Right => TextAlignmentType::Left,
        TextAlignmentType::Center => TextAlignmentType::Center,
    }
}
