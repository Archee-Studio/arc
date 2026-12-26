use std::collections::BTreeMap;

use acadrust::{CadDocument, Handle};

#[derive(Clone, Debug)]
pub(super) struct Seat {
    pub(super) handle: Handle,
    pub(super) owner: Handle,
    pub(super) after: Vec<Handle>,
}

pub(super) fn before(doc: &CadDocument, owner: Handle, handle: Handle) -> Vec<Handle> {
    let mut out = Vec::new();
    let record = doc.block_records.iter().find(|own| own.handle == owner);
    let order = record.map_or(&[][..], |own| own.entity_handles.as_slice());
    let at = order.iter().rposition(|own| *own == handle).unwrap_or(0);
    for own in order.get(..at).unwrap_or_default().iter().rev() {
        out.push(*own);
        if doc.get_entity(*own).is_some() {
            break;
        }
    }
    out
}

pub(super) fn seated(doc: &mut CadDocument, seats: &[Seat]) {
    let mut owners: BTreeMap<Handle, Vec<&Seat>> = BTreeMap::new();
    for seat in seats {
        owners.entry(seat.owner).or_default().push(seat);
    }
    for (owner, seats) in owners {
        let Some(record) = doc.block_records.iter().find(|own| own.handle == owner) else {
            continue;
        };
        let name = record.name.clone();
        let mut order = record.entity_handles.clone();
        listed(&mut order, &seats);
        if let Some(record) = doc.block_records.get_mut(&name) {
            record.entity_handles = order;
        }
    }
}

fn listed(order: &mut Vec<Handle>, seats: &[&Seat]) {
    let mut ahead: BTreeMap<Handle, Option<Handle>> = BTreeMap::new();
    for seat in seats {
        ahead.insert(seat.handle, seat.after.first().copied());
    }
    for seat in seats {
        for (at, own) in seat.after.iter().enumerate() {
            ahead
                .entry(*own)
                .or_insert_with(|| seat.after.get(at + 1).copied());
        }
    }
    for held in order.iter() {
        ahead.remove(held);
    }
    let mut waiting: BTreeMap<Option<Handle>, Vec<Handle>> = BTreeMap::new();
    for (own, before) in &ahead {
        waiting.entry(*before).or_default().push(*own);
    }
    let roots = waiting.keys().copied();
    let roots: Vec<Option<Handle>> = roots
        .filter(|root| root.is_none_or(|root| !ahead.contains_key(&root)))
        .collect();
    for root in roots {
        let mut run = Vec::new();
        let mut next = waiting.remove(&root).unwrap_or_default();
        while !next.is_empty() {
            let last = next.last().copied();
            run.append(&mut next);
            next = waiting.remove(&last).unwrap_or_default();
        }
        let spot = root
            .and_then(|root| order.iter().position(|own| *own == root))
            .map_or(0, |spot| spot + 1);
        order.splice(spot..spot, run);
    }
}
