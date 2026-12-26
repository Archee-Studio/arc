mod gauged;

use serde::Serialize;
use serde::ser::{SerializeMap, SerializeSeq, Serializer};

use gauged::gauged;

use super::{
    Attrib, Block, Color, Item, Label, Layer, Lettering, Mark, PartGroup, Run, SCENE_VERSION,
    Sheet, Viewport,
};

const WHOLE: f64 = 9_007_199_254_740_992.0;

struct Num(f64);

impl Serialize for Num {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        if !self.0.is_finite() {
            return Err(serde::ser::Error::custom(
                "a scene number is not finite; the reader must drop such an entity",
            ));
        }
        if self.0.abs() >= WHOLE {
            return out.serialize_f64(self.0);
        }
        let rounded = (self.0 * 1e6).round() / 1e6 + 0.0;
        if rounded.fract() == 0.0 && rounded.abs() < WHOLE {
            out.serialize_i64(whole(rounded))
        } else {
            out.serialize_f64(rounded)
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "a whole number below 2^53 converts exactly"
)]
const fn whole(value: f64) -> i64 {
    value as i64
}

struct Nums<'a>(&'a [f64]);

impl Serialize for Nums<'_> {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut seq = out.serialize_seq(Some(self.0.len()))?;
        for value in self.0 {
            seq.serialize_element(&Num(*value))?;
        }
        seq.end()
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Index(index) => out.serialize_i16(*index),
            Self::Rgb([r, g, b]) => out.serialize_str(&format!("#{r:02x}{g:02x}{b:02x}")),
        }
    }
}

fn some<M: SerializeMap>(map: &mut M, key: &str, value: f64) -> Result<(), M::Error> {
    if value != 0.0 {
        map.serialize_entry(key, &Num(value))?;
    }
    Ok(())
}

fn not_one<M: SerializeMap>(map: &mut M, key: &str, value: f64) -> Result<(), M::Error> {
    if (value - 1.0).abs() > f64::EPSILON {
        map.serialize_entry(key, &Num(value))?;
    }
    Ok(())
}

fn on<M: SerializeMap>(map: &mut M, key: &str) -> Result<(), M::Error> {
    map.serialize_entry(key, &true)
}

fn nums<M: SerializeMap>(map: &mut M, key: &str, values: &[f64]) -> Result<(), M::Error> {
    if !values.is_empty() {
        map.serialize_entry(key, &Nums(values))?;
    }
    Ok(())
}

fn text<M: SerializeMap>(map: &mut M, lettering: &Lettering) -> Result<(), M::Error> {
    map.serialize_entry("t", if lettering.multi { "M" } else { "T" })?;
    map.serialize_entry("p", &Nums(&lettering.at))?;
    map.serialize_entry("ht", &Num(lettering.height))?;
    some(map, "ro", lettering.rotation)?;
    map.serialize_entry("s", &lettering.text)?;
    if let Some(anchor) = lettering.anchor {
        map.serialize_entry("j", &anchor)?;
    }
    if let Some(width) = lettering.width {
        map.serialize_entry("wd", &Num(width))?;
    }
    not_one(map, "wf", lettering.factor)?;
    some(map, "ob", lettering.oblique)?;
    if let Some(runs) = &lettering.runs {
        map.serialize_entry("rn", &Lines(runs))?;
    }
    Ok(())
}

struct Lines<'a>(&'a [Vec<Run>]);

impl Serialize for Lines<'_> {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut seq = out.serialize_seq(Some(self.0.len()))?;
        for line in self.0 {
            seq.serialize_element(line)?;
        }
        seq.end()
    }
}

impl Serialize for Run {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Text { text, height } => {
                let mut seq = out.serialize_seq(Some(2))?;
                seq.serialize_element(text)?;
                seq.serialize_element(&Num(*height))?;
                seq.end()
            }
            Self::Stack {
                upper,
                lower,
                kind,
                height,
            } => {
                let mut seq = out.serialize_seq(Some(4))?;
                seq.serialize_element(upper)?;
                seq.serialize_element(lower)?;
                seq.serialize_element(&kind.to_string())?;
                seq.serialize_element(&Num(*height))?;
                seq.end()
            }
        }
    }
}

struct Attribs<'a>(&'a [Attrib]);

impl Serialize for Attribs<'_> {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut seq = out.serialize_seq(Some(self.0.len()))?;
        for attrib in self.0 {
            seq.serialize_element(&One(attrib))?;
        }
        seq.end()
    }
}

struct One<'a>(&'a Attrib);

impl Serialize for One<'_> {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut map = out.serialize_map(None)?;
        map.serialize_entry("g", &self.0.tag)?;
        map.serialize_entry("s", &self.0.text)?;
        map.serialize_entry("p", &Nums(&self.0.at))?;
        map.serialize_entry("ht", &Num(self.0.height))?;
        some(&mut map, "ro", self.0.rotation)?;
        map.end()
    }
}

struct Loops<'a>(&'a [Vec<f64>]);

impl Serialize for Loops<'_> {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut seq = out.serialize_seq(Some(self.0.len()))?;
        for ring in self.0 {
            seq.serialize_element(&Nums(ring))?;
        }
        seq.end()
    }
}

impl Serialize for Item {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut map = out.serialize_map(None)?;
        let look = &self.look;
        map.serialize_entry("h", &look.handle)?;
        map.serialize_entry("l", &look.layer)?;
        if let Some(color) = &look.color {
            map.serialize_entry("c", color)?;
        }
        if let Some(linetype) = &look.linetype {
            map.serialize_entry("lt", linetype)?;
        }
        if let Some(stretch) = look.stretch {
            map.serialize_entry("lz", &Num(stretch))?;
        }
        if let Some(weight) = look.lineweight {
            map.serialize_entry("lw", &weight)?;
        }
        match &self.mark {
            Mark::Line(ends) => {
                map.serialize_entry("t", "L")?;
                map.serialize_entry("p", &Nums(ends))?;
            }
            Mark::Poly {
                points,
                bulges,
                closed,
            } => {
                map.serialize_entry("t", "P")?;
                map.serialize_entry("p", &Nums(points))?;
                if bulges.iter().any(|bulge| *bulge != 0.0) {
                    map.serialize_entry("b", &Nums(bulges))?;
                }
                if *closed {
                    on(&mut map, "z")?;
                }
            }
            Mark::Circle { centre, radius } => {
                map.serialize_entry("t", "C")?;
                map.serialize_entry("p", &Nums(centre))?;
                map.serialize_entry("r", &Num(*radius))?;
            }
            Mark::Arc {
                centre,
                radius,
                angles,
            } => {
                map.serialize_entry("t", "A")?;
                map.serialize_entry("p", &Nums(centre))?;
                map.serialize_entry("r", &Num(*radius))?;
                map.serialize_entry("a", &Nums(angles))?;
            }
            Mark::Ellipse {
                centre,
                major,
                ratio,
                params,
            } => {
                map.serialize_entry("t", "E")?;
                map.serialize_entry("p", &Nums(centre))?;
                map.serialize_entry("m", &Nums(major))?;
                map.serialize_entry("q", &Num(*ratio))?;
                if let Some(params) = params {
                    map.serialize_entry("a", &Nums(params))?;
                }
            }
            Mark::Spline(curve) => {
                map.serialize_entry("t", "S")?;
                if curve.control.is_empty() {
                    nums(&mut map, "fp", &curve.fit)?;
                } else {
                    map.serialize_entry("cp", &Nums(&curve.control))?;
                }
                map.serialize_entry("d", &curve.degree)?;
                if !curve.control.is_empty() {
                    nums(&mut map, "k", &curve.knots)?;
                    nums(&mut map, "wt", &curve.weights)?;
                }
                if curve.closed {
                    on(&mut map, "z")?;
                }
            }
            Mark::Text(lettering) => text(&mut map, lettering)?,
            Mark::Dimension {
                block,
                measurement,
                kind,
                text,
                gauge,
            } => {
                map.serialize_entry("t", "D")?;
                map.serialize_entry("bk", block)?;
                if let Some(measurement) = measurement {
                    map.serialize_entry("m", &Num(*measurement))?;
                }
                map.serialize_entry("dt", kind)?;
                if let Some(text) = text {
                    map.serialize_entry("s", text)?;
                }
                if let Some(gauge) = gauge {
                    gauged(&mut map, *kind, gauge)?;
                }
            }
            Mark::Hatch(fill) => {
                map.serialize_entry("t", "H")?;
                map.serialize_entry("ls", &Loops(&fill.loops))?;
                if fill.solid {
                    on(&mut map, "so")?;
                }
                if let Some(pattern) = &fill.pattern {
                    map.serialize_entry("pn", pattern)?;
                }
                if !fill.solid {
                    some(&mut map, "an", fill.angle)?;
                    not_one(&mut map, "sc", fill.scale)?;
                    if !fill.lines.is_empty() {
                        map.serialize_entry("pl", &Loops(&fill.lines))?;
                    }
                }
            }
            Mark::Insert(placed) => {
                map.serialize_entry("t", "I")?;
                map.serialize_entry("bk", &placed.block)?;
                map.serialize_entry("p", &Nums(&placed.at))?;
                not_one(&mut map, "sx", placed.scale[0])?;
                not_one(&mut map, "sy", placed.scale[1])?;
                some(&mut map, "ro", placed.rotation)?;
                if !placed.attribs.is_empty() {
                    map.serialize_entry("at", &Attribs(&placed.attribs))?;
                }
                if let Some(array) = &placed.array {
                    map.serialize_entry("ar", &Nums(array))?;
                }
            }
            Mark::Point(at) => {
                map.serialize_entry("t", "PT")?;
                map.serialize_entry("p", &Nums(at))?;
            }
            Mark::Solid(points) => {
                map.serialize_entry("t", "SO")?;
                map.serialize_entry("p", &Nums(points))?;
            }
        }
        map.end()
    }
}

impl Serialize for Layer {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut map = out.serialize_map(None)?;
        map.serialize_entry("n", &self.name)?;
        map.serialize_entry("c", &self.color)?;
        map.serialize_entry("lt", &self.linetype)?;
        if let Some(weight) = self.lineweight {
            map.serialize_entry("lw", &weight)?;
        }
        if self.off {
            on(&mut map, "f")?;
        }
        if self.locked {
            on(&mut map, "k")?;
        }
        map.end()
    }
}

impl Serialize for Block {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut map = out.serialize_map(None)?;
        map.serialize_entry("n", &self.name)?;
        if let Some(base) = &self.base {
            map.serialize_entry("o", &Nums(base))?;
        }
        map.serialize_entry("e", &self.items)?;
        map.end()
    }
}

impl Serialize for Viewport {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut map = out.serialize_map(None)?;
        map.serialize_entry("c", &Nums(&self.centre))?;
        map.serialize_entry("w", &Num(self.width))?;
        map.serialize_entry("h", &Num(self.height))?;
        map.serialize_entry("vc", &Nums(&self.view))?;
        map.serialize_entry("vh", &Num(self.view_height))?;
        some(&mut map, "tw", self.twist)?;
        if !self.frozen.is_empty() {
            map.serialize_entry("fz", &self.frozen)?;
        }
        map.end()
    }
}

impl Serialize for PartGroup {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut map = out.serialize_map(None)?;
        map.serialize_entry("k", &self.key)?;
        map.serialize_entry("n", &self.name)?;
        if self.annotates {
            on(&mut map, "a")?;
        }
        map.end()
    }
}

struct Grouped<'a>(&'a [Option<u32>]);

impl Serialize for Grouped<'_> {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut seq = out.serialize_seq(Some(self.0.len()))?;
        for group in self.0 {
            seq.serialize_element(&group.map_or(-1, i64::from))?;
        }
        seq.end()
    }
}

struct Pairs<'a, V>(&'a [(String, V)]);

impl<V: Serialize> Serialize for Pairs<'_, V> {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut map = out.serialize_map(Some(self.0.len()))?;
        for (key, value) in self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

struct Dashes<'a>(&'a [(String, Vec<f64>)]);

impl Serialize for Dashes<'_> {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut map = out.serialize_map(Some(self.0.len()))?;
        for (name, parts) in self.0 {
            map.serialize_entry(name, &Nums(parts))?;
        }
        map.end()
    }
}

impl Serialize for Sheet {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        let mut map = out.serialize_map(None)?;
        map.serialize_entry("v", &SCENE_VERSION)?;
        map.serialize_entry("u", &self.units)?;
        map.serialize_entry("ly", &self.layout)?;
        if !self.views.is_empty() {
            map.serialize_entry("vs", &self.views)?;
        }
        map.serialize_entry("x", &Nums(&self.extents))?;
        map.serialize_entry("l", &self.layers)?;
        map.serialize_entry("b", &self.blocks)?;
        map.serialize_entry("e", &self.items)?;
        if let Some(model) = &self.model {
            map.serialize_entry("m", model)?;
        }
        if !self.viewports.is_empty() {
            map.serialize_entry("vp", &self.viewports)?;
        }
        if !self.parts.is_empty() {
            map.serialize_entry("pt", &Pairs(&self.parts))?;
        }
        if !self.groups.is_empty() {
            map.serialize_entry("pk", &self.groups)?;
            map.serialize_entry("pg", &Grouped(&self.group_of))?;
        }
        if !self.linetypes.is_empty() {
            map.serialize_entry("ln", &Dashes(&self.linetypes))?;
        }
        if self.paper_dashes {
            map.serialize_entry("pl", &true)?;
        }
        if !self.bundles.is_empty() {
            map.serialize_entry("gr", &self.bundles)?;
        }
        if self.labels.iter().any(|own| *own != Label::default()) {
            let named: Vec<[&str; 2]> = self
                .labels
                .iter()
                .map(|own| [own.name.as_str(), own.about.as_str()])
                .collect();
            map.serialize_entry("gn", &named)?;
        }
        if !self.skipped.is_empty() {
            map.serialize_entry("sk", &Pairs(&self.skipped))?;
        }
        map.end()
    }
}

#[cfg(test)]
#[path = "wire.test.rs"]
mod tests;
