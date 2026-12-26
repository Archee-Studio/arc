use std::collections::{BTreeMap, BTreeSet};
use std::sync::{LazyLock, Mutex};

use arc_design::{Design, Fact, Library, Node, Quantity, Value, design};
use arc_mesh::{InertiaTensor, MassProps, combine_mass_props, skin_of, weigh};
use arc_solid::Body;
use arc_syntax::nearest_within;

use crate::verify::under;

const MASS: [i16; 5] = [0, 6, 0, 0, 0];
const LENGTH: [i16; 5] = [6, 0, 0, 0, 0];
const DENSITY: [i16; 5] = [-18, 6, 0, 0, 0];
const VOLUME: [i16; 5] = [18, 0, 0, 0, 0];
const AREA: [i16; 5] = [12, 0, 0, 0, 0];
const INERTIA: [i16; 5] = [12, 6, 0, 0, 0];
const CLOSEST: usize = 3;
const M2_TO_MM2: f64 = 1e6;
pub(crate) const MEASURED: &str = "measured on the shape";

#[derive(Clone, Copy, Default)]
struct Sum {
    mass: f64,
    volume: f64,
    area: f64,
    missing: bool,
}

static KNOWN: LazyLock<Mutex<BTreeMap<String, Option<f64>>>> = LazyLock::new(Mutex::default);

fn known(material: &str) -> Option<f64> {
    if let Ok(cache) = KNOWN.lock()
        && let Some(found) = cache.get(material)
    {
        return *found;
    }
    let found =
        asked(material).and_then(|found| density(found.root.find("found")?.fact("density")?));
    if let Ok(mut cache) = KNOWN.lock() {
        cache.insert(material.to_owned(), found);
    }
    found
}

fn asked(material: &str) -> Option<Design> {
    let text = format!(
        "arc 0.1.0\nuse std/material\npart ask {{\n  found = material {{ name = {material:?} }}\n}}\n"
    );
    Library::load("ask.arcl", &|_| Some(text.clone()))
        .ok()
        .and_then(|library| design(&library, None).ok())
        .map(|(found, _)| found)
}

static GRADES: LazyLock<Vec<String>> = LazyLock::new(|| {
    let rows =
        asked("steel").and_then(|found| Some(found.root.find("found")?.fact("rows")?.clone()));
    let Some(Value::List(rows)) = rows else {
        return Vec::new();
    };
    let named = rows.iter().filter_map(|row| match row {
        Value::Record(fields) => fields.iter().find(|(name, _)| name == "name")?.1.text(),
        _ => None,
    });
    named.map(str::to_owned).collect()
});

fn closest(material: &str) -> Vec<&'static str> {
    let mut rest: Vec<&'static str> = GRADES.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    while out.len() < CLOSEST {
        let Some(near) = nearest_within(material, rest.iter().copied(), 3) else {
            break;
        };
        rest.retain(|grade| !grade.eq_ignore_ascii_case(near));
        out.push(near);
    }
    out
}

pub(crate) struct Stranger {
    pub(crate) path: String,
    pub(crate) material: String,
    pub(crate) closest: Vec<&'static str>,
}

pub(crate) fn strangers(design: &Design) -> Vec<Stranger> {
    let found = design.root.walk().filter_map(|node| {
        let material = node.fact("material")?.text()?;
        if !node.walk().any(|inner| inner.solid) || known(material).is_some() {
            return None;
        }
        let chain = chain(&design.root, &node.path);
        let weighed = chain
            .iter()
            .any(|node| node.fact("mass").is_some() || node.fact("density").is_some());
        (!weighed).then(|| Stranger {
            path: node.path.clone(),
            material: material.to_owned(),
            closest: closest(material),
        })
    });
    found.collect()
}

fn density(value: &Value) -> Option<f64> {
    value
        .number()
        .filter(|quantity| quantity.dims == DENSITY)
        .map(|quantity| quantity.base)
}

pub(crate) fn chain<'d>(root: &'d Node, path: &str) -> Vec<&'d Node> {
    let mut out = vec![root];
    let rest = path.strip_prefix(root.path.as_str()).unwrap_or("");
    let names = rest.split('#').next().unwrap_or("").split('.');
    for name in names.filter(|name| !name.is_empty()) {
        let next = out.last().and_then(|node| node.find(name));
        let Some(next) = next else { break };
        out.push(next);
    }
    out
}

pub(crate) fn dense(chain: &[&Node]) -> Option<f64> {
    chain.iter().rev().find_map(|node| {
        node.fact("density").and_then(density).or_else(|| {
            let material = node.fact("material")?.text()?;
            known(material)
        })
    })
}

pub(crate) fn density_kg_m3(root: &Node, path: &str, volume_mm3: f64) -> Option<f64> {
    let chain = chain(root, path);
    let given = chain
        .last()
        .and_then(|node| node.fact("mass")?.number())
        .map(|quantity| quantity.base);
    match given {
        Some(mass_kg) if volume_mm3 > 0.0 => Some(mass_kg / (volume_mm3 * 1e-9)),
        _ => dense(&chain).map(|value| value * 1e9),
    }
}

fn fact(
    name: &str,
    base: f64,
    dims: [i16; 5],
    unit: &str,
    from: &Fact,
    rests: &BTreeSet<String>,
) -> Fact {
    Fact {
        name: name.to_owned(),
        value: Value::Number(Quantity {
            base,
            dims,
            unit: Some(unit.to_owned()),
            fit: None,
            worked: true,
        }),
        formula: MEASURED.to_owned(),
        input: false,
        hidden: false,
        file: from.file.clone(),
        line: from.line,
        spot: None,
        origin: None,
        rests: rests.iter().cloned().collect(),
    }
}

fn instance_key(body_path: &str, node_path: &str) -> String {
    if let Some(rest) = body_path.strip_prefix(node_path)
        && let Some(after) = rest.strip_prefix('#')
    {
        let id = after.split('.').next().unwrap_or("");
        return format!("{node_path}#{id}");
    }
    node_path.to_owned()
}

fn value_fact(name: &str, value: Value, from: &Fact, rests: &BTreeSet<String>) -> Fact {
    Fact {
        name: name.to_owned(),
        value,
        formula: MEASURED.to_owned(),
        input: false,
        hidden: false,
        file: from.file.clone(),
        line: from.line,
        spot: None,
        origin: None,
        rests: rests.iter().cloned().collect(),
    }
}

fn put(
    node: &mut Node,
    sums: &[(String, Sum)],
    above: &BTreeSet<String>,
    com: Option<[f64; 3]>,
    inertia: Option<InertiaTensor>,
) {
    let (shape, make) = node.formed();
    let heavy: BTreeSet<String> = shape.iter().chain(&make).chain(above).cloned().collect();
    for (_, sum) in sums.iter().filter(|(path, _)| *path == node.path) {
        let Some(first) = node.facts.first().cloned() else {
            continue;
        };
        let mut add =
            |name: &str, base: f64, dims: [i16; 5], unit: &str, rests: &BTreeSet<String>| {
                if node.facts.iter().all(|fact| fact.name != name) {
                    node.facts.push(fact(name, base, dims, unit, &first, rests));
                }
            };
        if !sum.missing {
            add("mass", sum.mass, MASS, "kg", &heavy);
        }
        add("volume", sum.volume, VOLUME, "cm^3", &shape);
        add("area", sum.area, AREA, "cm^2", &shape);
    }
    if let Some(first) = node.facts.first().cloned() {
        if let Some(at) = com
            && node.facts.iter().all(|fact| fact.name != "com")
        {
            let items = at
                .into_iter()
                .map(|coord| {
                    Value::Number(Quantity {
                        base: coord,
                        dims: LENGTH,
                        unit: Some("mm".to_owned()),
                        fit: None,
                        worked: true,
                    })
                })
                .collect();
            node.facts
                .push(value_fact("com", Value::List(items), &first, &heavy));
        }
        if let Some(tensor) = inertia
            && node.facts.iter().all(|fact| fact.name != "inertia")
        {
            let entry = |name: &str, val: f64| {
                (
                    name.to_owned(),
                    Value::Number(Quantity {
                        base: val * M2_TO_MM2,
                        dims: INERTIA,
                        unit: Some("kg*m^2".to_owned()),
                        fit: None,
                        worked: true,
                    }),
                )
            };
            let fields = vec![
                entry("ixx", tensor.ixx),
                entry("iyy", tensor.iyy),
                entry("izz", tensor.izz),
                entry("ixy", tensor.ixy),
                entry("ixz", tensor.ixz),
                entry("iyz", tensor.iyz),
            ];
            node.facts
                .push(value_fact("inertia", Value::Record(fields), &first, &heavy));
        }
    }
    let facts = node.facts.iter();
    let own = facts.filter(|fact| ["material", "density"].contains(&fact.name.as_str()));
    let mut above = above.clone();
    above.extend(own.flat_map(|fact| node.grounds(fact)));
    for child in &mut node.nodes {
        put(child, sums, &above, None, None);
    }
}

#[derive(Default)]
pub(crate) struct Found {
    pub(crate) notes: Vec<String>,
    pub(crate) middle: Option<arc_solid::V3>,
    pub(crate) com: Option<[f64; 3]>,
    pub(crate) inertia: Option<InertiaTensor>,
}

pub(crate) fn mass(design: &Design, bodies: &[Body]) -> Option<f64> {
    if let Some(given) = design.root.fact("mass").and_then(Value::number) {
        return Some(given.base);
    }
    let mut total = 0.0;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for body in bodies {
        let weight = weigh(body).ok()?;
        let chain = chain(&design.root, &body.path);
        let override_node = chain.iter().find_map(|node| {
            node.fact("mass")?
                .number()
                .map(|q| (node.path.as_str(), q.base))
        });
        if let Some((node_path, mass_kg)) = override_node {
            if seen.insert(instance_key(&body.path, node_path)) {
                total += mass_kg;
            }
        } else {
            let found = dense(&chain).map(|dense| dense * weight.volume)?;
            total += found;
        }
    }
    (!bodies.is_empty()).then_some(total)
}

pub(crate) fn fill(design: &mut Design, bodies: &[Body]) -> Found {
    let all = design.root.path.clone();
    fill_under(design, bodies, &[all])
}

pub(crate) fn fill_under(design: &mut Design, bodies: &[Body], paths: &[String]) -> Found {
    let asked = |body: &&Body| paths.iter().any(|path| under(&body.path, path));
    let bodies: Vec<&Body> = bodies.iter().filter(asked).collect();
    let mut sums: Vec<(String, Sum)> = Vec::new();
    let mut notes = Vec::new();
    let mut bare: Vec<String> = Vec::new();
    let mut moment = arc_solid::V3::default();
    let mut whole = 0.0;
    let mut parts: Vec<MassProps> = Vec::new();
    let mut inertia_missing = false;
    let skins = crate::pool::map_lpt(&bodies, |body| body.leaves.len(), |body| skin_of(body));
    let mut ready = Vec::with_capacity(bodies.len());
    let mut override_vol: BTreeMap<String, f64> = BTreeMap::new();
    for (body, built) in bodies.into_iter().zip(skins) {
        let skin = match built {
            Ok(skin) => skin,
            Err(err) => {
                notes.push(err.to_string());
                continue;
            }
        };
        let weight = skin.weight();
        let chain = chain(&design.root, &body.path);
        let top_override = chain.iter().enumerate().find_map(|(idx, node)| {
            node.fact("mass")?
                .number()
                .map(|q| (idx, node.path.clone(), q.base))
        });
        if let Some((_, ref node_path, _)) = top_override {
            let key = instance_key(&body.path, node_path);
            *override_vol.entry(key).or_insert(0.0) += weight.volume;
        }
        ready.push((body, skin, weight, top_override));
    }
    let mut seen_override: BTreeSet<(String, String)> = BTreeSet::new();
    let mut seen_root_override: BTreeSet<String> = BTreeSet::new();
    for (body, skin, weight, top_override) in ready {
        let chain = chain(&design.root, &body.path);
        let density_base = dense(&chain);
        let (found, density_kg_m3) = if let Some((_, ref node_path, mass_kg)) = top_override {
            let key = instance_key(&body.path, node_path);
            let total_vol = override_vol.get(&key).copied().unwrap_or(0.0);
            if total_vol > 0.0 {
                (
                    Some(mass_kg * (weight.volume / total_vol)),
                    Some(mass_kg / (total_vol * 1e-9)),
                )
            } else {
                (Some(0.0), None)
            }
        } else {
            (
                density_base.map(|dense| dense * weight.volume),
                density_base.map(|dense| dense * 1e9),
            )
        };
        if found.is_none() {
            bare.push(body.path.clone());
        }
        if let Some(props) = density_kg_m3.and_then(|d| skin.mass_props(d)) {
            parts.push(props);
        } else {
            inertia_missing = true;
        }
        let body_mass = found.unwrap_or(0.0);
        moment = moment + weight.middle * body_mass;
        if let Some((_, ref node_path, mass_kg)) = top_override {
            let key = instance_key(&body.path, node_path);
            if seen_root_override.insert(key) {
                whole += mass_kg;
            }
        } else {
            whole += body_mass;
        }
        for (idx, node) in chain.iter().enumerate() {
            let slot = sums.iter().position(|(path, _)| *path == node.path);
            let slot = slot.unwrap_or_else(|| {
                sums.push((node.path.clone(), Sum::default()));
                sums.len() - 1
            });
            let contrib = match &top_override {
                Some((ov_idx, ov_path, ov_mass)) if *ov_idx > idx => {
                    let key = instance_key(&body.path, ov_path);
                    if seen_override.insert((node.path.clone(), key)) {
                        *ov_mass
                    } else {
                        0.0
                    }
                }
                _ => body_mass,
            };
            if let Some((_, sum)) = sums.get_mut(slot) {
                sum.mass += contrib;
                sum.volume += weight.volume;
                sum.area += weight.area;
                sum.missing |= found.is_none();
            }
        }
    }
    if !bare.is_empty() {
        let more = bare.len().saturating_sub(4);
        bare.truncate(4);
        let tail = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        notes.push(format!(
            "no mass for {}{tail}: give a `material` that std/material knows, or `density = 7850 kg/m^3`",
            bare.join(", ")
        ));
    }
    let all_present = sums.iter().all(|(_, sum)| !sum.missing);
    let assembly = (!parts.is_empty() && !inertia_missing && all_present)
        .then(|| combine_mass_props(&parts))
        .flatten();
    let com = assembly.map(|props| props.com);
    let inertia = assembly.map(|props| props.inertia_com);
    put(&mut design.root, &sums, &BTreeSet::new(), com, inertia);
    Found {
        notes,
        middle: (whole > 0.0 && all_present).then(|| moment * (1.0 / whole)),
        com,
        inertia,
    }
}
