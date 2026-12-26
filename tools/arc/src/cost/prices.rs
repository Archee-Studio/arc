use std::collections::BTreeMap;
use std::fs;

use serde::Deserialize;

use super::index::{EMPTY_SLOT, hash_ascii_ci};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Making {
    pub(super) hour: f64,
    pub(super) setup_min: f64,
    pub(super) cm3_per_min: BTreeMap<String, f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Surface {
    pub(super) per_kg: Option<f64>,
    pub(super) per_m2: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fitting {
    pub(super) hour: f64,
    pub(super) hours: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(super) struct Prices {
    pub(super) currency: String,
    pub(super) count: Option<u32>,
    pub(super) budget: Option<f64>,
    pub(super) allowance_mm: f64,
    pub(super) per_kg: BTreeMap<String, f64>,
    pub(super) making: Option<Making>,
    pub(super) each: BTreeMap<String, f64>,
    pub(super) heat_per_kg: BTreeMap<String, f64>,
    pub(super) surface: BTreeMap<String, Surface>,
    pub(super) fitting: Option<Fitting>,
    pub(super) transport: Option<f64>,
    pub(super) tax_percent: Option<f64>,
}

const SHAPE: &str = r#"{ "currency": "USD", "count": 1, "budget": 900, "allowance_mm": 3, "per_kg": { "C45": 1.6 }, "making": { "hour": 35, "setup_min": 20, "cm3_per_min": { "C45": 12 } }, "each": { "PART SIZE": 4.2, "MADE_PART": 180 }, "heat_per_kg": { "quenched and tempered": 1.2 }, "surface": { "zinc plated": { "per_m2": 9 }, "black oxide": { "per_kg": 0.8 } }, "fitting": { "hour": 25, "hours": 6 }, "transport": 40, "tax_percent": 10 }"#;

pub(super) struct PriceMap<'a, T> {
    entries: Vec<(&'a str, u64, &'a T)>,
    slots: Vec<u32>,
    mask: usize,
}

impl<'a, T> PriceMap<'a, T> {
    fn new(from: &'a BTreeMap<String, T>) -> Self {
        let count = from.len();
        if count == 0 {
            return Self {
                entries: Vec::new(),
                slots: Vec::new(),
                mask: 0,
            };
        }
        let cap = count.saturating_mul(2).next_power_of_two().max(8);
        let mask = cap.saturating_sub(1);
        let mut slots = vec![EMPTY_SLOT; cap];
        let mut entries: Vec<(&'a str, u64, &'a T)> = Vec::with_capacity(count);
        for (key, val) in from {
            let hash = hash_ascii_ci(key.as_bytes());
            if let Some(pos) = find_insert_slot(&slots, &entries, mask, key, hash)
                && let Ok(new_idx) = u32::try_from(entries.len())
            {
                entries.push((key.as_str(), hash, val));
                if let Some(cell) = slots.get_mut(pos) {
                    *cell = new_idx;
                }
            }
        }
        Self {
            entries,
            slots,
            mask,
        }
    }

    pub(super) fn get(&self, name: &str) -> Option<&'a T> {
        if self.slots.is_empty() {
            return None;
        }
        let hash = hash_ascii_ci(name.as_bytes());
        let mut pos = usize::try_from(hash).unwrap_or(0) & self.mask;
        while let Some(&slot) = self.slots.get(pos) {
            if slot == EMPTY_SLOT {
                return None;
            }
            if let Ok(idx) = usize::try_from(slot)
                && let Some((existing, existing_hash, val)) = self.entries.get(idx)
                && *existing_hash == hash
                && existing.eq_ignore_ascii_case(name)
            {
                return Some(*val);
            }
            pos = pos.wrapping_add(1) & self.mask;
        }
        None
    }
}

fn find_insert_slot<T>(
    slots: &[u32],
    entries: &[(&str, u64, &T)],
    mask: usize,
    key: &str,
    hash: u64,
) -> Option<usize> {
    let mut pos = usize::try_from(hash).unwrap_or(0) & mask;
    while let Some(&slot) = slots.get(pos) {
        if slot == EMPTY_SLOT {
            return Some(pos);
        }
        if let Ok(idx) = usize::try_from(slot)
            && let Some((existing, existing_hash, _)) = entries.get(idx)
            && *existing_hash == hash
            && existing.eq_ignore_ascii_case(key)
        {
            return None;
        }
        pos = pos.wrapping_add(1) & mask;
    }
    None
}

pub(super) struct PriceLookup<'a> {
    pub(super) per_kg: PriceMap<'a, f64>,
    pub(super) cm3_per_min: PriceMap<'a, f64>,
    pub(super) each: PriceMap<'a, f64>,
    pub(super) heat_per_kg: PriceMap<'a, f64>,
    pub(super) surface: PriceMap<'a, Surface>,
}

impl<'a> PriceLookup<'a> {
    pub(super) fn new(prices: &'a Prices) -> Self {
        let cm3_per_min = prices.making.as_ref().map_or_else(
            || PriceMap {
                entries: Vec::new(),
                slots: Vec::new(),
                mask: 0,
            },
            |making| PriceMap::new(&making.cm3_per_min),
        );
        Self {
            per_kg: PriceMap::new(&prices.per_kg),
            cm3_per_min,
            each: PriceMap::new(&prices.each),
            heat_per_kg: PriceMap::new(&prices.heat_per_kg),
            surface: PriceMap::new(&prices.surface),
        }
    }
}

impl Prices {
    pub(super) fn load(path: &str) -> Result<Self, String> {
        if path.is_empty() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(path).map_err(|err| format!("{path}: {err}\n"))?;
        let prices: Self = serde_json::from_str(&text)
            .map_err(|err| format!("{path}: {err}\n    fix: write it like {SHAPE}\n"))?;
        prices
            .wrong()
            .map_or(Ok(prices), |wrong| Err(format!("{path}: {wrong}\n")))
    }

    fn wrong(&self) -> Option<String> {
        if self.count == Some(0) {
            return Some("`count` is how many machines to make, 1 or more".to_owned());
        }
        let making = self.making.iter();
        let plain = [
            ("budget", self.budget.unwrap_or(0.0)),
            ("allowance_mm", self.allowance_mm),
            ("transport", self.transport.unwrap_or(0.0)),
            ("tax_percent", self.tax_percent.unwrap_or(0.0)),
        ];
        let fitting = self.fitting.iter();
        let fitting = fitting.flat_map(|one| [("hour", one.hour), ("hours", one.hours)]);
        let surface = self.surface.iter().flat_map(|(name, one)| {
            let given = [one.per_kg, one.per_m2].into_iter().flatten();
            given.map(move |price| (name.as_str(), price))
        });
        let work = making
            .clone()
            .flat_map(|making| [("hour", making.hour), ("setup_min", making.setup_min)]);
        let listed = self
            .per_kg
            .iter()
            .chain(&self.each)
            .chain(&self.heat_per_kg);
        let listed = listed.map(|(name, price)| (name.as_str(), *price));
        let all = plain.into_iter().chain(work).chain(listed);
        let mut all = all.chain(fitting).chain(surface);
        if let Some((name, _)) = all.find(|(_, value)| !value.is_finite() || *value < 0.0) {
            return Some(format!("`{name}` must be 0 or more"));
        }
        let both = |one: &Surface| one.per_kg.is_some() == one.per_m2.is_some();
        if let Some((name, _)) = self.surface.iter().find(|(_, one)| both(one)) {
            return Some(format!(
                "`surface` of `{name}` takes `per_kg` or `per_m2`, one of them"
            ));
        }
        let mut rates = making.flat_map(|making| &making.cm3_per_min);
        let bad = rates.find(|(_, rate)| !rate.is_finite() || **rate <= 0.0);
        bad.map(|(name, _)| format!("`cm3_per_min` of `{name}` must be more than 0"))
    }
}
