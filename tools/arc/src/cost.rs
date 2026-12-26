mod index;
mod money;
mod prices;
pub(crate) mod scorecard;
mod tell;

use arc_design::{Design, Value};
use serde::Serialize;

use crate::folder::find;
use crate::show::render::parts::{Bought, Found, found};
use crate::show::render::stock::{Spec, Stock, spec};
use money::Money;
use prices::{PriceLookup, Prices};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Verdict {
    Within,
    Over,
    Unsure,
}

#[derive(Debug, Serialize)]
struct Extra {
    what: &'static str,
    of: String,
    each: Option<Money>,
}

#[derive(Debug, Serialize)]
struct Line {
    name: String,
    count: usize,
    bought: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    material: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stock: Option<Stock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    base: Option<Money>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    extras: Vec<Extra>,
    #[serde(skip_serializing_if = "Option::is_none")]
    each: Option<Money>,
    amount: Money,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    needs: Vec<String>,
    #[serde(skip)]
    quoted: bool,
}

impl Line {
    fn unit(&self) -> Money {
        let extras = self.extras.iter().filter_map(|extra| extra.each);
        self.base.into_iter().chain(extras).sum()
    }

    fn priced(mut self, machines: u32) -> Self {
        let unit = self.unit();
        self.each = self.needs.is_empty().then_some(unit);
        let count = u32::try_from(self.count).unwrap_or(u32::MAX);
        self.amount = unit.times(count).times(machines);
        self
    }
}

#[derive(Debug, Serialize)]
struct Fitting {
    hour: f64,
    hours: f64,
    amount: Money,
}

#[derive(Debug, Serialize)]
struct Tax {
    percent: f64,
    amount: Money,
}

#[derive(Debug, Serialize)]
struct Cost {
    name: String,
    currency: String,
    machines: u32,
    lines: Vec<Line>,
    parts: Money,
    #[serde(skip_serializing_if = "Option::is_none")]
    fitting: Option<Fitting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transport: Option<Money>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tax: Option<Tax>,
    known: Money,
    open: usize,
    not_in: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    budget: Option<Money>,
    #[serde(skip_serializing_if = "Option::is_none")]
    verdict: Option<Verdict>,
}

fn making(
    spec: &Spec,
    count: usize,
    prices: &Prices,
    lookup: &PriceLookup<'_>,
    needs: &mut Vec<String>,
) -> Option<Money> {
    let known = spec.material.as_deref().unwrap_or_default();
    let shown = if known.is_empty() {
        "its material"
    } else {
        known
    };
    let kilo = lookup.per_kg.get(known);
    let making = prices.making.as_ref();
    let rate = making.and_then(|_| lookup.cm3_per_min.get(known));
    let mass = spec.stock.as_ref().and_then(|stock| stock.kg);
    if spec.material.is_none() {
        needs.push("a `material`".to_owned());
    } else if mass.is_none() {
        needs.push(format!("the `density` of {shown}"));
    }
    if kilo.is_none() {
        needs.push(format!("`per_kg` of {shown}"));
    }
    if making.is_none() {
        needs.push("`making`".to_owned());
    } else if rate.is_none() {
        needs.push(format!("`cm3_per_min` of {shown}"));
    }
    let (stock, making) = spec.stock.as_ref().zip(making)?;
    let alike = f64::from(prices.count.unwrap_or(1)) * f64::from(u32::try_from(count).ok()?);
    let minutes = making.setup_min / alike + stock.cut_mm3 / 1000.0 / rate?;
    let each = stock.kg?.mul_add(*kilo?, minutes / 60.0 * making.hour);
    Some(Money::of(each))
}

fn heat(spec: &Spec, lookup: &PriceLookup<'_>, needs: &mut Vec<String>) -> Option<Extra> {
    let of = spec.heat.clone()?;
    let kind = of.split(',').next().unwrap_or(&of);
    let names = [spec.name.as_str(), of.as_str(), kind];
    let rate = names.iter().find_map(|name| lookup.heat_per_kg.get(name));
    if rate.is_none() {
        needs.push(format!("`heat_per_kg` of \"{kind}\""));
    } else if spec.mass.is_none() {
        needs.push("the `density` for its mass".to_owned());
    }
    let each = rate.zip(spec.mass).map(|(rate, kg)| Money::of(rate * kg));
    Some(Extra {
        what: "heat treatment",
        of,
        each,
    })
}

fn surface(
    what: &'static str,
    of: Option<&String>,
    spec: &Spec,
    lookup: &PriceLookup<'_>,
    needs: &mut Vec<String>,
) -> Option<Extra> {
    let of = of?.clone();
    let rate = lookup.surface.get(&of);
    let each = rate.and_then(|rate| match (rate.per_kg, rate.per_m2) {
        (Some(price), _) => spec.mass.map(|kg| Money::of(price * kg)),
        (None, price) => price
            .zip(spec.area_m2)
            .map(|(price, m2)| Money::of(price * m2)),
    });
    if rate.is_none() {
        needs.push(format!("`surface` of \"{of}\""));
    } else if each.is_none() {
        needs.push("the `density` for its mass".to_owned());
    }
    Some(Extra { what, of, each })
}

fn made(design: &Design, one: &Found<'_>, prices: &Prices, lookup: &PriceLookup<'_>) -> Line {
    let spec = spec(design, one, prices.allowance_mm);
    let quote = lookup.each.get(&spec.name).map(|price| Money::of(*price));
    let mut needs = Vec::new();
    let mut extras = Vec::new();
    let base = quote.or_else(|| {
        let base = making(&spec, one.count, prices, lookup, &mut needs);
        extras.extend(heat(&spec, lookup, &mut needs));
        let finish = spec.finish.as_ref();
        extras.extend(surface("finish", finish, &spec, lookup, &mut needs));
        let coating = spec.coating.as_ref();
        extras.extend(surface("coating", coating, &spec, lookup, &mut needs));
        base
    });
    Line {
        name: spec.name,
        count: one.count,
        bought: false,
        material: spec.material,
        stock: spec.stock,
        base,
        extras,
        each: None,
        amount: Money::default(),
        needs,
        quoted: quote.is_some(),
    }
}

fn buy(one: &Bought<'_>, lookup: &PriceLookup<'_>) -> Line {
    let code = one.node.fact("code").and_then(Value::text).unwrap_or("");
    let name = format!("{} {code}", one.node.of);
    let names = [name.as_str(), one.node.of.as_str()];
    let base = names
        .iter()
        .find_map(|name| lookup.each.get(name))
        .map(|price| Money::of(*price));
    let needs = match base {
        Some(_) => Vec::new(),
        None => vec![format!("`each` of \"{name}\"")],
    };
    Line {
        name,
        count: one.count,
        bought: true,
        material: None,
        stock: None,
        base,
        extras: Vec::new(),
        each: None,
        amount: Money::default(),
        needs,
        quoted: true,
    }
}

fn cost(file: &str, prices: &str) -> Result<Cost, String> {
    let prices = Prices::load(prices)?;
    let lookup = PriceLookup::new(&prices);
    let (design, bodies) = find::build(file, None)?;
    let (parts, left) = found(&design.root, &bodies);
    let machines = prices.count.unwrap_or(1);
    let own = parts.iter().map(|one| made(&design, one, &prices, &lookup));
    let lines: Vec<Line> = own
        .chain(left.iter().map(|one| buy(one, &lookup)))
        .map(|line| line.priced(machines))
        .collect();
    let parts: Money = lines.iter().map(|line| line.amount).sum();
    let fitting = prices.fitting.as_ref().map(|given| Fitting {
        hour: given.hour,
        hours: given.hours,
        amount: Money::of(given.hour * given.hours).times(machines),
    });
    let transport = prices.transport.map(Money::of);
    let fitted = fitting.as_ref().map(|fitting| fitting.amount);
    let before: Money = [Some(parts), fitted, transport].into_iter().flatten().sum();
    let tax = prices.tax_percent.map(|percent| Tax {
        percent,
        amount: before.share(percent),
    });
    let taxed = tax.as_ref().map(|tax| tax.amount);
    let known: Money = [Some(before), taxed].into_iter().flatten().sum();
    let open = lines.iter().filter(|line| !line.needs.is_empty()).count();
    let budget = prices.budget.map(Money::of);
    let verdict = budget.map(|budget| match open {
        _ if known > budget => Verdict::Over,
        0 => Verdict::Within,
        _ => Verdict::Unsure,
    });
    let missing = [
        ("fitting", fitting.is_none()),
        ("transport", transport.is_none()),
        ("tax", tax.is_none()),
    ];
    let not_in = missing.iter().filter(|(_, gone)| *gone);
    Ok(Cost {
        name: design.root.name.clone(),
        currency: prices.currency,
        machines,
        lines,
        parts,
        fitting,
        transport,
        tax,
        known,
        open,
        not_in: not_in.map(|(name, _)| *name).collect(),
        budget,
        verdict,
    })
}

pub(crate) fn text(file: &str, prices: &str) -> Result<String, String> {
    cost(file, prices).map(|cost| tell::tell(&cost))
}

pub(crate) fn json(file: &str, prices: &str) -> Result<String, String> {
    let text = serde_json::to_string(&cost(file, prices)?);
    text.map(|text| format!("{text}\n"))
        .map_err(|err| format!("{err}\n"))
}
