use serde::ser::SerializeMap;

use super::super::gauge::{Gauge, LEADER, TOLERANCE};
use super::{Num, Nums, nums, some};

pub(super) fn gauged<M: SerializeMap>(
    map: &mut M,
    kind: u8,
    gauge: &Gauge,
) -> Result<(), M::Error> {
    nums(map, "p", &gauge.points)?;
    if let Some(line) = &gauge.line {
        map.serialize_entry("at", &Nums(line))?;
    }
    some(map, "ro", gauge.turn)?;
    if !gauge.text.is_empty() {
        map.serialize_entry("ov", &gauge.text)?;
    }
    if let Some(tied) = &gauge.tied {
        map.serialize_entry("tie", tied)?;
    }
    if matches!(kind, TOLERANCE | LEADER) {
        return Ok(());
    }
    if let Some(label) = &gauge.label {
        map.serialize_entry("lb", label)?;
    }
    if gauge.row > 0.0 {
        map.serialize_entry("dl", &Num(gauge.row))?;
    }
    let form = &gauge.form;
    let flag = |own: bool| if own { 1.0 } else { 0.0 };
    let numbers = [
        form.factor,
        f64::from(form.digits),
        f64::from(form.zeros),
        flag(form.comma),
        form.step,
        flag(form.plain),
        f64::from(gauge.moves),
    ];
    map.serialize_entry("fm", &Nums(&numbers))?;
    if !form.post.is_empty() {
        map.serialize_entry("po", &form.post)?;
    }
    Ok(())
}
