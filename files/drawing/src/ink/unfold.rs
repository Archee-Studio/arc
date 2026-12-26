use acadrust::CadDocument;
use acadrust::entities::attribute_definition::HorizontalAlignment;
use acadrust::entities::{
    AttributeEntity, EntityType, Insert, Table, Text, TextHorizontalAlignment,
};
use acadrust::types::Vector3;

const NESTED: usize = 4;

fn fielded(own: &AttributeEntity) -> EntityType {
    let mut text = Text::with_value(own.value.clone(), own.insertion_point)
        .with_height(own.height)
        .with_rotation(own.rotation);
    text.common.layer.clone_from(&own.common.layer);
    text.width_factor = own.width_factor;
    text.horizontal_alignment = match own.horizontal_alignment {
        HorizontalAlignment::Center => TextHorizontalAlignment::Center,
        HorizontalAlignment::Right => TextHorizontalAlignment::Right,
        HorizontalAlignment::Middle => TextHorizontalAlignment::Middle,
        _ => TextHorizontalAlignment::Left,
    };
    if text.horizontal_alignment != TextHorizontalAlignment::Left {
        text.alignment_point = Some(own.alignment_point);
    }
    EntityType::Text(text)
}

fn opened(doc: &CadDocument, own: &Insert, name: &str, depth: usize) -> Vec<EntityType> {
    let mut block = doc.block_records.iter();
    let Some(block) = block.find(|block| block.name.eq_ignore_ascii_case(name)) else {
        return Vec::new();
    };
    let inner: Vec<EntityType> = block
        .entity_handles
        .iter()
        .filter_map(|handle| doc.get_entity(*handle))
        .filter(|inner| !matches!(inner, EntityType::AttributeDefinition(_)))
        .flat_map(|inner| unfolded(doc, inner, depth + 1))
        .collect();
    own.explode(&inner)
}

fn seated(doc: &CadDocument, own: &Insert) -> Insert {
    let head = doc.block_records.get(&own.block_name);
    let head = head.and_then(|block| doc.get_entity(block.block_entity_handle));
    let mut out = own.clone();
    if let Some(EntityType::Block(head)) = head {
        let go = own.get_transform();
        out.insert_point = own.insert_point + go.apply(Vector3::ZERO) - go.apply(head.base_point);
    }
    out
}

fn picture(doc: &CadDocument, own: &Table, depth: usize) -> Vec<EntityType> {
    let way = own.horizontal_direction;
    let at = Insert::new(own.block_name.clone(), own.insertion_point);
    let at = at.with_rotation(way.y.atan2(way.x));
    opened(doc, &at, &own.block_name, depth)
}

pub(crate) fn unfolded(doc: &CadDocument, entity: &EntityType, depth: usize) -> Vec<EntityType> {
    if entity.common().invisible || depth > NESTED {
        return Vec::new();
    }
    match entity {
        EntityType::Insert(own) => {
            let mut out = opened(doc, &seated(doc, own), &own.block_name, depth);
            let shown = own.attributes.iter().filter(|own| !own.flags.invisible);
            out.extend(shown.map(fielded));
            out
        }
        EntityType::Table(own) => picture(doc, own, depth),
        other => vec![other.clone()],
    }
}
