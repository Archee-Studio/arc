use acadrust::objects::{Group, ObjectType};
use acadrust::{CadDocument, Handle};

use crate::change::want::Done;

pub(in crate::change) fn holding(doc: &CadDocument, handle: Handle) -> Vec<Handle> {
    let mut out: Vec<Handle> = doc
        .groups()
        .filter(|group| group.entities.contains(&handle))
        .map(|group| group.handle)
        .collect();
    out.sort_by_key(|handle| handle.value());
    out
}

fn tie(doc: &mut CadDocument, member: Handle, group: Handle) {
    if let Some(entity) = doc.get_entity_mut(member) {
        let common = entity.common_mut();
        if !common.reactors.contains(&group) {
            common.reactors.push(group);
        }
    }
}

fn loosen(doc: &mut CadDocument, member: Handle, group: Handle) {
    if let Some(entity) = doc.get_entity_mut(member) {
        entity.common_mut().reactors.retain(|own| *own != group);
    }
}

pub(in crate::change) fn join(doc: &mut CadDocument, groups: &[Handle], fresh: &[Handle]) {
    for own in groups {
        let mut added = Vec::new();
        if let Some(ObjectType::Group(group)) = doc.objects.get_mut(own) {
            for handle in fresh {
                if !group.entities.contains(handle) {
                    group.entities.push(*handle);
                    added.push(*handle);
                }
            }
        }
        for handle in added {
            tie(doc, handle, *own);
        }
    }
}

pub(in crate::change) fn leave(doc: &mut CadDocument, handle: Handle) {
    for own in holding(doc, handle) {
        let mut empty = false;
        if let Some(ObjectType::Group(group)) = doc.objects.get_mut(&own) {
            group.entities.retain(|member| *member != handle);
            empty = group.entities.is_empty();
        }
        if empty {
            dissolve(doc, own);
        }
    }
}

fn dissolve(doc: &mut CadDocument, own: Handle) {
    let Some(ObjectType::Group(group)) = doc.objects.remove(&own) else {
        return;
    };
    for member in group.entities {
        loosen(doc, member, own);
    }
    for object in doc.objects.values_mut() {
        if let ObjectType::Dictionary(names) = object {
            names.entries.retain(|(_, held)| *held != own);
        }
    }
}

pub(in crate::change) fn split(doc: &mut CadDocument, members: &[Handle]) -> Done<()> {
    let mut groups: Vec<Handle> = members
        .iter()
        .flat_map(|handle| holding(doc, *handle))
        .collect();
    groups.sort_by_key(|handle| handle.value());
    groups.dedup();
    if groups.is_empty() {
        return Err("these items are not in a group".to_owned());
    }
    for own in groups {
        dissolve(doc, own);
    }
    Ok(())
}

pub(in crate::change) fn make(doc: &mut CadDocument, members: &[Handle]) -> Done<()> {
    let mut entities: Vec<Handle> = Vec::new();
    for handle in members {
        if !entities.contains(handle) {
            entities.push(*handle);
        }
    }
    if entities.len() < 2 {
        return Err("a group needs two items or more".to_owned());
    }
    let shelf = doc.header.acad_group_dict_handle;
    let taken = |name: &str| match doc.objects.get(&shelf) {
        Some(ObjectType::Dictionary(names)) => names
            .entries
            .iter()
            .any(|(known, _)| known.eq_ignore_ascii_case(name)),
        _ => false,
    };
    if !matches!(doc.objects.get(&shelf), Some(ObjectType::Dictionary(_))) {
        return Err("this drawing has no list of groups to add to".to_owned());
    }
    let name = (1_usize..)
        .map(|n| format!("*A{n}"))
        .find(|name| !taken(name))
        .unwrap_or_default();
    let handle = doc.allocate_handle();
    let group = Group {
        handle,
        owner: shelf,
        entities: entities.clone(),
        ..Group::with_description(name.as_str(), "")
    };
    doc.objects.insert(handle, ObjectType::Group(group));
    if let Some(ObjectType::Dictionary(names)) = doc.objects.get_mut(&shelf) {
        names.add_entry(name, handle);
    }
    for member in entities {
        tie(doc, member, handle);
    }
    Ok(())
}

pub(in crate::change) fn copied(doc: &mut CadDocument, pairs: &[(Handle, Handle)]) -> Done<()> {
    let mut whole: Vec<(Handle, Vec<Handle>)> = Vec::new();
    for group in doc.groups() {
        let twins: Option<Vec<Handle>> = group
            .entities
            .iter()
            .map(|own| {
                pairs
                    .iter()
                    .find(|(from, _)| from == own)
                    .map(|(_, to)| *to)
            })
            .collect();
        if let Some(twins) = twins.filter(|twins| twins.len() > 1) {
            whole.push((group.handle, twins));
        }
    }
    whole.sort_by_key(|(handle, _)| handle.value());
    for (_, twins) in whole {
        make(doc, &twins)?;
    }
    Ok(())
}
