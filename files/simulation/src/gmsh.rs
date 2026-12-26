use std::iter::Enumerate;
use std::str::Lines;

use crate::{Model, SimulationError, broken};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Listed,
    Blocks,
}

struct Rows<'a> {
    lines: Enumerate<Lines<'a>>,
    at: usize,
}

impl<'a> Rows<'a> {
    fn next(&mut self) -> Option<&'a str> {
        let (index, line) = self.lines.next()?;
        self.at = index + 1;
        Some(line.trim())
    }

    fn need(&mut self) -> Result<&'a str, SimulationError> {
        self.next()
            .ok_or_else(|| broken(self.at, "the file ends in the middle of a section"))
    }

    fn numbers<T: std::str::FromStr>(&mut self, least: usize) -> Result<Vec<T>, SimulationError> {
        let line = self.need()?;
        let found: Vec<T> = line
            .split_ascii_whitespace()
            .map_while(|word| word.parse().ok())
            .collect();
        if found.len() < least {
            return Err(broken(
                self.at,
                format!("expected {least} numbers, got `{line}`"),
            ));
        }
        Ok(found)
    }

    fn close(&mut self, name: &str) -> Result<(), SimulationError> {
        let line = self.need()?;
        if line == name {
            Ok(())
        } else {
            Err(broken(self.at, format!("expected `{name}`, got `{line}`")))
        }
    }
}

fn kind(code: usize) -> String {
    match code {
        1 => "2-node line",
        2 => "3-node triangle",
        3 => "4-node quadrangle",
        4 => "4-node tetrahedron",
        5 => "8-node hexahedron",
        6 => "6-node prism",
        7 => "5-node pyramid",
        8 => "3-node line",
        9 => "6-node triangle",
        10 => "9-node quadrangle",
        11 => "10-node tetrahedron",
        12 => "27-node hexahedron",
        15 => "point",
        16 => "8-node quadrangle",
        17 => "20-node hexahedron",
        _ => return format!("element of Gmsh type {code}"),
    }
    .to_owned()
}

fn point(own: &[f64], from: usize, at: usize) -> Result<[f64; 3], SimulationError> {
    match own.get(from..) {
        Some(&[x, y, z, ..]) => Ok([x, y, z]),
        _ => Err(broken(at, "a node needs three coordinates")),
    }
}

fn first(own: &[usize], index: usize) -> usize {
    own.get(index).copied().unwrap_or(0)
}

fn nodes(rows: &mut Rows<'_>, layout: Layout, model: &mut Model) -> Result<(), SimulationError> {
    if layout == Layout::Listed {
        for _ in 0..first(&rows.numbers(1)?, 0) {
            let own = rows.numbers::<f64>(4)?;
            model.node(point(&own, 1, rows.at)?);
        }
        return rows.close("$EndNodes");
    }
    for _ in 0..first(&rows.numbers(4)?, 0) {
        let count = first(&rows.numbers(4)?, 3);
        for _ in 0..count {
            rows.need()?;
        }
        for _ in 0..count {
            let own = rows.numbers::<f64>(3)?;
            model.node(point(&own, 0, rows.at)?);
        }
    }
    rows.close("$EndNodes")
}

fn elements(rows: &mut Rows<'_>, layout: Layout, model: &mut Model) -> Result<(), SimulationError> {
    let count = first(&rows.numbers(1)?, 0);
    for _ in 0..count {
        if layout == Layout::Blocks {
            let own = rows.numbers::<usize>(4)?;
            for _ in 0..first(&own, 3) {
                rows.need()?;
                model.element(kind(first(&own, 2)));
            }
        } else {
            let own = rows.numbers::<usize>(3)?;
            model.element(kind(first(&own, 1)));
        }
    }
    rows.close("$EndElements")
}

fn groups(rows: &mut Rows<'_>, model: &mut Model) -> Result<(), SimulationError> {
    for _ in 0..first(&rows.numbers(1)?, 0) {
        let line = rows.need()?;
        let name = line.split('"').nth(1).unwrap_or(line);
        model.groups.push(name.to_owned());
    }
    rows.close("$EndPhysicalNames")
}

pub(crate) fn parse(text: &str) -> Result<Model, SimulationError> {
    let mut rows = Rows {
        lines: text.lines().enumerate(),
        at: 0,
    };
    let mut model = Model::default();
    let mut layout = Layout::Blocks;
    while let Some(line) = rows.next() {
        if line == "$MeshFormat" {
            let head = rows.need()?;
            let mut words = head.split_ascii_whitespace();
            let version = words.next().unwrap_or("");
            layout = match version {
                "4.1" => Layout::Blocks,
                "2" | "2.0" | "2.1" | "2.2" => Layout::Listed,
                _ => {
                    return Err(broken(
                        rows.at,
                        format!(
                            "Arc reads Gmsh files of version 2.2 and 4.1, and this one is {version}; save it again with `gmsh FILE -save -format msh41 -o NEW.msh`"
                        ),
                    ));
                }
            };
            if words.next() != Some("0") {
                return Err(broken(
                    rows.at,
                    "the mesh is saved as binary; save it as text with `gmsh FILE -save -format msh41 -o NEW.msh`",
                ));
            }
            model.format = format!("Gmsh mesh, version {version}");
            rows.close("$EndMeshFormat")?;
            continue;
        }
        if model.format.is_empty() {
            return Err(broken(
                rows.at.max(1),
                "a Gmsh mesh starts with `$MeshFormat`",
            ));
        }
        match line {
            "$PhysicalNames" => groups(&mut rows, &mut model)?,
            "$Nodes" => nodes(&mut rows, layout, &mut model)?,
            "$Elements" => elements(&mut rows, layout, &mut model)?,
            _ => {}
        }
    }
    if model.format.is_empty() {
        return Err(broken(1, "the file is empty"));
    }
    Ok(model)
}
