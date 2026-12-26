use std::str::Lines;

const TABLE: &str = include_str!("patterns.pat");

pub(super) struct Stroke {
    pub(super) angle: f64,
    pub(super) base: [f64; 2],
    pub(super) offset: [f64; 2],
    pub(super) dashes: Vec<f64>,
}

fn stroke(line: &str) -> Option<Stroke> {
    let mut numbers = line.split(',').map(|part| part.trim().parse::<f64>().ok());
    let mut next = || numbers.next().flatten();
    let (angle, base, offset) = (next()?, [next()?, next()?], [next()?, next()?]);
    Some(Stroke {
        angle,
        base,
        offset,
        dashes: numbers.collect::<Option<_>>()?,
    })
}

fn after<'t>(name: &str) -> Option<Lines<'t>> {
    let mut lines = TABLE.lines();
    lines.find(|line| line.strip_prefix('*') == Some(name))?;
    Some(lines)
}

pub(super) fn iso(name: &str) -> Option<Vec<Stroke>> {
    after(name)?
        .take_while(|line| !line.starts_with('*'))
        .map(stroke)
        .collect()
}

#[cfg(test)]
#[path = "patterns.test.rs"]
mod tests;
