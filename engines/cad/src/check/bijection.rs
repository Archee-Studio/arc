use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::paper::{Item, STACK, Sheet, TABLE};
use crate::standard::TypedFit;

const PART: &str = "ARC_PART";
const BOM_HEADS: [&str; 9] = ["NO", "NO.", "POS", "POS.", "ITEM", "STT", "TT", "№", "序号"];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BijectionReport {
    pub bom_parts: Vec<usize>,
    pub balloon_parts: Vec<usize>,
    pub missing: Vec<usize>,
    pub unknown: Vec<usize>,
    pub duplicates: Vec<usize>,
    pub toleranced_diameters: usize,
    pub bare_diameters: usize,
}

impl BijectionReport {
    #[must_use]
    pub const fn is_bijection(&self) -> bool {
        self.missing.is_empty() && self.unknown.is_empty() && self.duplicates.is_empty()
    }

    #[must_use]
    pub const fn diameter_total(&self) -> usize {
        self.toleranced_diameters + self.bare_diameters
    }

    #[must_use]
    pub fn fit_coverage(&self) -> f64 {
        let total = self.diameter_total();
        if total == 0 {
            return 1.0;
        }
        let num = f64::from(u32::try_from(self.toleranced_diameters).unwrap_or(u32::MAX));
        let den = f64::from(u32::try_from(total).unwrap_or(u32::MAX));
        num / den
    }
}

fn is_bom_head(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let upper = trimmed.to_ascii_uppercase();
    BOM_HEADS
        .iter()
        .any(|head| upper == *head || trimmed == *head)
}

fn parse_part_no(text: &str) -> Option<usize> {
    let number = text.trim().parse::<usize>().ok()?;
    (number > 0).then_some(number)
}

fn collect_bom_counts(items: &[Item], counts: &mut BTreeMap<usize, usize>) {
    for item in items {
        let Item::Sign(sign) = item else {
            continue;
        };
        if sign.name != TABLE {
            continue;
        }
        let Some(grid) = &sign.grid else {
            continue;
        };
        let max_row = grid.rows.len().saturating_sub(1);
        let head = grid
            .slots
            .iter()
            .filter(|slot| is_bom_head(&slot.text) && (slot.row == max_row || slot.row == 0))
            .max_by_key(|slot| slot.row);
        let Some(head) = head else {
            continue;
        };
        let mut column_numbers = Vec::new();
        let mut valid_column = true;
        for slot in &grid.slots {
            if slot.column != head.column || slot.row == head.row {
                continue;
            }
            let trimmed = slot.text.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(number) = parse_part_no(trimmed) {
                column_numbers.push(number);
            } else {
                valid_column = false;
                break;
            }
        }
        if valid_column && !column_numbers.is_empty() {
            for number in column_numbers {
                *counts.entry(number).or_insert(0) += 1;
            }
        }
    }
}

fn collect_balloon_counts(items: &[Item], counts: &mut BTreeMap<usize, usize>) {
    for item in items {
        let Item::Sign(sign) = item else {
            continue;
        };
        if sign.name != PART {
            continue;
        }
        for tag in &sign.tags {
            if let Some(number) = parse_part_no(&tag.words.text) {
                *counts.entry(number).or_insert(0) += 1;
            }
        }
    }
}

fn is_diameter_label(label: &str) -> bool {
    label.contains('\u{2300}') || label.contains("%%c") || label.contains("%%C")
}

fn has_signed_deviation(token: &str) -> bool {
    if let Some(rest) = token.strip_prefix(['+', '-']) {
        return rest.chars().next().is_some_and(|ch| ch.is_ascii_digit());
    }
    false
}

fn has_attached_iso_fit(token: &str) -> bool {
    let stripped = token
        .trim_start_matches('\u{2300}')
        .trim_start_matches("%%c")
        .trim_start_matches("%%C")
        .trim_matches(|ch: char| ",;()[]".contains(ch));
    let Some(split) = stripped.find(|ch: char| ch.is_ascii_alphabetic()) else {
        return false;
    };
    let Some((prefix, suffix)) = stripped.split_at_checked(split) else {
        return false;
    };
    if prefix.is_empty()
        || !prefix
            .chars()
            .all(|ch| ch.is_ascii_digit() || ch == '.' || ch == ',')
    {
        return false;
    }
    is_iso_fit_token(suffix)
}

fn is_iso_fit_token(token: &str) -> bool {
    if !token.contains('/') && token.starts_with('M') {
        return false;
    }
    TypedFit::parse(token).is_ok()
}

fn has_iso_fit_or_tolerance(label: &str) -> bool {
    if label.contains(STACK)
        || label.contains('\u{b1}')
        || label.contains("%%p")
        || label.contains("%%P")
        || label.contains("+/-")
    {
        return true;
    }
    for raw in label.split_whitespace() {
        let token = raw.trim_matches(|ch: char| ",;()[]".contains(ch));
        if token.is_empty() {
            continue;
        }
        if is_iso_fit_token(token) || has_attached_iso_fit(token) || has_signed_deviation(token) {
            return true;
        }
    }
    false
}

fn count_diameters(items: &[Item]) -> (usize, usize) {
    let mut toleranced = 0_usize;
    let mut bare = 0_usize;
    for item in items {
        let Item::Dim(dim) = item else {
            continue;
        };
        if !is_diameter_label(&dim.label) {
            continue;
        }
        if has_iso_fit_or_tolerance(&dim.label) {
            toleranced += 1;
        } else {
            bare += 1;
        }
    }
    (toleranced, bare)
}

#[must_use]
pub fn prove_bijection(sheet: &Sheet) -> BijectionReport {
    let mut bom_counts = BTreeMap::new();
    collect_bom_counts(&sheet.frame, &mut bom_counts);
    if bom_counts.is_empty() {
        collect_bom_counts(&sheet.items, &mut bom_counts);
    }
    let mut balloon_counts = BTreeMap::new();
    collect_balloon_counts(&sheet.items, &mut balloon_counts);

    let bom_set: BTreeSet<usize> = bom_counts.keys().copied().collect();
    let balloon_set: BTreeSet<usize> = balloon_counts.keys().copied().collect();

    let missing = bom_set.difference(&balloon_set).copied().collect();
    let unknown = balloon_set.difference(&bom_set).copied().collect();

    let mut dup_set = BTreeSet::new();
    for (&part, &count) in bom_counts.iter().chain(balloon_counts.iter()) {
        if count > 1 {
            dup_set.insert(part);
        }
    }

    let (toleranced_diameters, bare_diameters) = count_diameters(&sheet.items);

    BijectionReport {
        bom_parts: bom_set.into_iter().collect(),
        balloon_parts: balloon_set.into_iter().collect(),
        missing,
        unknown,
        duplicates: dup_set.into_iter().collect(),
        toleranced_diameters,
        bare_diameters,
    }
}
