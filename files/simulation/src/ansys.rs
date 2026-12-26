use std::collections::{BTreeMap, BTreeSet};

use crate::{Model, SimulationError, broken};

struct Shape {
    whole: usize,
    whole_wide: usize,
    part_wide: usize,
}

fn shape(line: &str) -> Option<Shape> {
    let inside = line.trim().strip_prefix('(')?.strip_suffix(')')?;
    let mut own = Shape {
        whole: 0,
        whole_wide: 0,
        part_wide: 0,
    };
    for piece in inside.split(',') {
        let piece = piece.trim().to_ascii_lowercase();
        let split = piece.find(['i', 'e'])?;
        let (count, rest) = piece.split_at_checked(split)?;
        let wide = rest.get(1..)?.split('.').next()?.parse().ok()?;
        if rest.starts_with('i') {
            own.whole = count.parse().unwrap_or(1);
            own.whole_wide = wide;
        } else {
            own.part_wide = wide;
        }
    }
    (own.whole_wide > 0).then_some(own)
}

fn cell(line: &str, at: usize, wide: usize) -> Option<&str> {
    let end = (at + wide).min(line.len());
    line.get(at..end)
        .map(str::trim)
        .filter(|own| !own.is_empty())
}

fn words(line: &str) -> Vec<String> {
    line.split(',')
        .map(|own| own.trim().to_uppercase())
        .collect()
}

struct Archive<'a> {
    lines: Vec<&'a str>,
    kinds: BTreeMap<usize, String>,
    model: Model,
}

impl Archive<'_> {
    fn shape(&self, at: usize) -> Result<Shape, SimulationError> {
        self.lines
            .get(at)
            .and_then(|line| shape(line))
            .ok_or_else(|| broken(at + 1, "expected a number format such as `(3i9,6e21.13e3)`"))
    }

    fn nodes(&mut self, at: usize) -> Result<usize, SimulationError> {
        let own = self.shape(at + 1)?;
        let mut row = at + 2;
        while let Some(line) = self.lines.get(row).copied() {
            if line.trim() == "-1" || line.starts_with(['N', 'n']) {
                return Ok(row + 1);
            }
            let mut place = [0.0; 3];
            for (index, slot) in place.iter_mut().enumerate() {
                let from = own.whole * own.whole_wide + index * own.part_wide;
                if let Some(raw) = cell(line, from, own.part_wide) {
                    *slot = raw
                        .parse()
                        .map_err(|_bad| broken(row + 1, format!("`{raw}` is no coordinate")))?;
                }
            }
            self.model.node(place);
            row += 1;
        }
        Err(broken(row, "the list of nodes has no end"))
    }

    fn elements(&mut self, at: usize) -> Result<usize, SimulationError> {
        let own = self.shape(at + 1)?;
        let solid = self
            .lines
            .get(at)
            .is_some_and(|line| line.to_uppercase().contains("SOLID"));
        if !solid {
            return Err(broken(
                at + 1,
                "Arc reads the solid form of EBLOCK only; write the archive with `CDWRITE`",
            ));
        }
        let mut row = at + 2;
        while let Some(line) = self.lines.get(row).copied() {
            if line.trim() == "-1" {
                return Ok(row + 1);
            }
            let read = |index: usize| -> Option<usize> {
                cell(line, index * own.whole_wide, own.whole_wide)?
                    .parse()
                    .ok()
            };
            let (Some(kind), Some(count)) = (read(1), read(8)) else {
                return Err(broken(row + 1, "this element has no type or node count"));
            };
            let name = self
                .kinds
                .get(&kind)
                .map_or_else(|| format!("element of type {kind}"), Clone::clone);
            self.model.element(name);
            row += 1 + count.saturating_sub(8).div_ceil(own.whole.max(1));
        }
        Err(broken(row, "the list of elements has no end"))
    }
}

pub(crate) fn parse(text: &str) -> Result<Model, SimulationError> {
    let mut own = Archive {
        lines: text.lines().collect(),
        kinds: BTreeMap::new(),
        model: Model::named("Ansys archive"),
    };
    let mut materials = BTreeSet::new();
    let mut found = false;
    let mut at = 0;
    while let Some(line) = own.lines.get(at).copied() {
        let words = words(line);
        let word = |index: usize| words.get(index).map_or("", String::as_str);
        let mut next = at + 1;
        match word(0) {
            "ET" => {
                if let Ok(index) = word(1).parse() {
                    own.kinds.insert(index, format!("ELEMENT{}", word(2)));
                }
            }
            "NBLOCK" => next = own.nodes(at)?,
            "EBLOCK" => next = own.elements(at)?,
            "CMBLOCK" => own.model.groups.push(word(1).to_owned()),
            "MPDATA" => {
                let id = if word(1).starts_with('R') {
                    word(4)
                } else {
                    word(2)
                };
                materials.insert(id.to_owned());
            }
            "D" => own.model.supports += 1,
            "F" | "SFE" => own.model.loads += 1,
            "ACEL" => {
                let pulls = |own: &String| own.parse::<f64>().is_ok_and(|value| value.abs() > 0.0);
                own.model.loads += usize::from(words.iter().skip(1).any(pulls));
            }
            _ => {
                at = next;
                continue;
            }
        }
        found = true;
        at = next;
    }
    own.model.materials = materials.len();
    if found {
        Ok(own.model)
    } else {
        Err(broken(
            1,
            "no NBLOCK, EBLOCK or ET is in this file, so it is no Ansys archive",
        ))
    }
}
