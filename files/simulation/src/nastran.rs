use std::collections::BTreeSet;

use crate::{Model, SimulationError, broken};

const LOADS: [&str; 9] = [
    "FORCE", "FORCE1", "MOMENT", "MOMENT1", "PLOAD", "PLOAD2", "PLOAD4", "GRAV", "RFORCE",
];
const ELEMENTS: [&str; 24] = [
    "CTETRA", "CHEXA", "CPENTA", "CPYRAM", "CQUAD4", "CQUAD8", "CQUADR", "CTRIA3", "CTRIA6",
    "CTRIAR", "CSHEAR", "CBAR", "CBEAM", "CBEND", "CROD", "CONROD", "CTUBE", "CBUSH", "CELAS1",
    "CELAS2", "CGAP", "CVISC", "CONM1", "CONM2",
];

fn fields(line: &str) -> Vec<&str> {
    if line.contains(',') {
        return line.split(',').map(str::trim).collect();
    }
    let head = line.get(..8).unwrap_or(line);
    let wide = if head.trim_end().ends_with('*') {
        16
    } else {
        8
    };
    let mut own = vec![head.trim()];
    let mut at = 8;
    while at < line.len() && at < 72 {
        let end = (at + wide).min(line.len());
        own.push(line.get(at..end).unwrap_or("").trim());
        at += wide;
    }
    own
}

fn number(raw: &str) -> Option<f64> {
    if raw.is_empty() {
        return Some(0.0);
    }
    let plain = raw.to_ascii_uppercase().replace('D', "E");
    if let Ok(value) = plain.parse() {
        return Some(value);
    }
    let split = plain.get(1..)?.rfind(['+', '-'])? + 1;
    let (whole, power) = plain.split_at_checked(split)?;
    format!("{whole}E{power}").parse().ok()
}

fn quoted(line: &str) -> String {
    line.split(['\'', '"'])
        .nth(1)
        .unwrap_or_else(|| line.get(7..).unwrap_or(""))
        .trim()
        .to_owned()
}

pub(crate) fn parse(text: &str) -> Result<Model, SimulationError> {
    let lines: Vec<&str> = text
        .lines()
        .map(|line| line.split('$').next().unwrap_or("").trim_end())
        .collect();
    let mut model = Model::named("Nastran deck");
    let mut supports = BTreeSet::new();
    let mut cards = 0_usize;
    for (index, line) in lines.iter().enumerate() {
        let upper = line.trim_start().to_ascii_uppercase();
        if upper.starts_with("INCLUDE") {
            model.others.push(quoted(line.trim_start()));
            continue;
        }
        if let Some(rest) = upper.strip_prefix("SOL ") {
            model.format = format!("Nastran deck, solution {}", rest.trim());
            continue;
        }
        let own = fields(line);
        let name = own
            .first()
            .map(|word| word.trim_end_matches('*').to_ascii_uppercase())
            .unwrap_or_default();
        let long = own.first().is_some_and(|word| word.ends_with('*'));
        match name.as_str() {
            "GRID" => {
                let mut own = own;
                if long && let Some(next) = lines.get(index + 1) {
                    own.extend(fields(next).into_iter().skip(1));
                }
                let mut at = [0.0; 3];
                for (slot, raw) in at.iter_mut().zip(own.iter().skip(3)) {
                    *slot = number(raw).ok_or_else(|| {
                        broken(index + 1, format!("`{raw}` is no coordinate of a GRID"))
                    })?;
                }
                model.node(at);
            }
            "MAT1" | "MAT2" | "MAT8" | "MAT9" | "MAT10" => model.materials += 1,
            "SPC" | "SPC1" | "SPCD" => {
                supports.insert(own.get(1).copied().unwrap_or("").to_owned());
            }
            known if LOADS.contains(&known) => model.loads += 1,
            known if ELEMENTS.contains(&known) => model.element(known),
            _ => continue,
        }
        cards += 1;
    }
    model.supports = supports.len();
    if cards == 0 && model.others.is_empty() {
        return Err(broken(
            1,
            "no GRID, element or load is in this file, so it is no Nastran deck",
        ));
    }
    Ok(model)
}
