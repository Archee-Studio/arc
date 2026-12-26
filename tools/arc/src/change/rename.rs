use acadrust::entities::EntityType;
use acadrust::{CadDocument, Handle};
use arc_design::Value;

use super::find::Target;
use super::give::Given;
use super::want::{Done, colour, flag, linetype, long, text, weight};

fn free(kind: &str, new: &str, taken: Option<String>) -> Done<()> {
    let odd = new.is_empty()
        || new.starts_with('*')
        || new.contains(['<', '>', '/', '\\', '"', ':', ';', '?', '*', '|', '=', '`']);
    if odd {
        return Err(format!("`{new}` cannot be the name of a {kind}"));
    }
    taken.map_or(Ok(()), |held| {
        Err(format!("the drawing has a {kind} `{held}` already"))
    })
}

fn each(doc: &mut CadDocument, mut edit: impl FnMut(&mut EntityType)) {
    let handles: Vec<Handle> = doc.entities().map(|own| own.common().handle).collect();
    for handle in handles {
        let Some(mut entity) = doc.get_entity(handle).cloned() else {
            continue;
        };
        edit(&mut entity);
        if doc.get_entity(handle) != Some(&entity)
            && let Some(held) = doc.get_entity_mut(handle)
        {
            *held = entity;
        }
    }
}

fn swap(held: &mut String, old: &str, new: &str) {
    if held.eq_ignore_ascii_case(old) {
        new.clone_into(held);
    }
}

pub(super) fn layer(doc: &mut CadDocument, old: &str, new: &str) -> Done<()> {
    doc.rename_layer(old, new).map_err(|err| err.to_string())?;
    each(doc, |entity| {
        if let EntityType::Insert(own) = entity {
            for held in &mut own.attributes {
                swap(&mut held.common.layer, old, new);
            }
        }
    });
    Ok(())
}

fn style(doc: &mut CadDocument, old: &str, new: &str) -> Done<()> {
    doc.text_styles
        .rename(old, new)
        .map_err(|err| err.to_string())?;
    for own in doc.dim_styles.iter_mut() {
        swap(&mut own.dimtxsty, old, new);
    }
    swap(&mut doc.header.current_text_style_name, old, new);
    swap(&mut doc.header.dim_text_style_name, old, new);
    each(doc, |entity| match entity {
        EntityType::Text(own) => swap(&mut own.style, old, new),
        EntityType::MText(own) => swap(&mut own.style, old, new),
        EntityType::AttributeDefinition(own) => swap(&mut own.text_style, old, new),
        EntityType::Insert(own) => own
            .attributes
            .iter_mut()
            .for_each(|held| swap(&mut held.text_style, old, new)),
        EntityType::Table(own) => own
            .rows
            .iter_mut()
            .flat_map(|row| &mut row.cells)
            .flat_map(|cell| &mut cell.contents)
            .for_each(|held| swap(&mut held.text_style_name, old, new)),
        _ => {}
    });
    Ok(())
}

fn block(doc: &mut CadDocument, old: &str, new: &str) -> Done<()> {
    doc.block_records
        .rename(old, new)
        .map_err(|err| err.to_string())?;
    each(doc, |entity| match entity {
        EntityType::Insert(own) => swap(&mut own.block_name, old, new),
        EntityType::Block(own) => swap(&mut own.name, old, new),
        _ => {}
    });
    Ok(())
}

fn named(doc: &mut CadDocument, target: &Target, new: &str) -> Done<()> {
    let old = super::find::tell(target, doc);
    let old = old.as_ref().and_then(|own| own.fact("name"));
    let Some(old) = old.and_then(Value::text).map(str::to_owned) else {
        return Ok(());
    };
    if old.eq_ignore_ascii_case("Standard") {
        return Err("every drawing needs its `Standard` style, so it keeps its name".to_owned());
    }
    let other = !old.eq_ignore_ascii_case(new);
    match target {
        Target::Layer(_) => {
            let held = doc.layers.get(new).filter(|_| other);
            free("layer", new, held.map(|own| own.name.clone()))?;
            layer(doc, &old, new)
        }
        Target::Style(_) => {
            let held = doc.text_styles.get(new).filter(|_| other);
            free("style", new, held.map(|own| own.name.clone()))?;
            style(doc, &old, new)
        }
        _ => {
            let held = doc.block_records.get(new).filter(|_| other);
            free("block", new, held.map(|own| own.name.clone()))?;
            block(doc, &old, new)
        }
    }
}

fn dress(doc: &mut CadDocument, target: &Target, name: &str, value: &Value) -> Done<()> {
    let kind = match target {
        Target::Layer(_) => "layer",
        Target::Style(_) => "style",
        _ => "block",
    };
    let wrong = || format!("`{name}` of a {kind} cannot be set");
    match target {
        Target::Layer(handle) => {
            let kept = match name {
                "linetype" => linetype(doc, text(name, value)?)?,
                _ => String::new(),
            };
            let Some(own) = doc.layers.iter_mut().find(|own| own.handle == *handle) else {
                return Ok(());
            };
            match name {
                "color" => {
                    own.color = colour(value)?;
                    (own.color_name, own.book_name) = (None, None);
                }
                "linetype" => own.line_type = kept,
                "weight" => own.line_weight = weight(value)?,
                "on" => own.flags.off = !flag(name, value)?,
                "frozen" => own.flags.frozen = flag(name, value)?,
                "locked" => own.flags.locked = flag(name, value)?,
                "plotted" => own.is_plottable = flag(name, value)?,
                _ => return Err(wrong()),
            }
        }
        Target::Style(handle) => {
            let Some(own) = doc.text_styles.iter_mut().find(|own| own.handle == *handle) else {
                return Ok(());
            };
            match name {
                "font" => text(name, value)?.clone_into(&mut own.font_file),
                "height" => own.height = long(name, value)?,
                "width" => own.width_factor = super::want::plain(name, value)?,
                _ => return Err(wrong()),
            }
        }
        _ => return Err(wrong()),
    }
    Ok(())
}

pub(super) fn set(doc: &mut CadDocument, target: &Target, given: &Given) -> Done<()> {
    for (name, value) in given {
        if name == "name" {
            named(doc, target, text(name, value)?)?;
        } else {
            dress(doc, target, name, value)?;
        }
    }
    Ok(())
}
