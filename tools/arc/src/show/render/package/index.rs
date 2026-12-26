use arc_syntax::Lines as _;

use super::DRAWINGS;
use super::Made;
use super::Order;
use super::Pack;
use crate::xml_escape;

const BLANK: &str = "__________";

fn cell(text: &str) -> String {
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

fn csv(rows: Vec<Vec<String>>) -> String {
    let mut out = String::new();
    for row in rows {
        let row: Vec<String> = row.iter().map(|text| cell(text)).collect();
        out.line(format_args!("{}", row.join(",")));
    }
    out
}

fn total(count: usize, order: &Order) -> String {
    order.quantity.map_or_else(String::new, |machines| {
        let machines = usize::try_from(machines).unwrap_or(usize::MAX);
        count.saturating_mul(machines).to_string()
    })
}

const HEAD: [&str; 14] = [
    "number",
    "name",
    "per machine",
    "total",
    "material",
    "envelope mm",
    "mass kg",
    "heat treatment",
    "surface finish",
    "coating",
    "roughness",
    "general tolerance",
    "tightest size tolerance",
    "files",
];

fn row(one: &Made, order: &Order) -> Vec<String> {
    let spec = &one.spec;
    let said = |text: &Option<String>| text.clone().unwrap_or_else(|| "not stated".to_owned());
    let none = |text: &Option<String>| text.clone().unwrap_or_else(|| "none stated".to_owned());
    let size = spec.stock.as_ref().map(|stock| stock.size.clone());
    let mass = spec
        .mass
        .map_or_else(|| "no density".to_owned(), |mass| format!("{mass:.2}"));
    vec![
        one.number.clone(),
        spec.name.clone(),
        one.count.to_string(),
        total(one.count, order),
        said(&spec.material),
        said(&size),
        mass,
        none(&spec.heat),
        none(&spec.finish),
        none(&spec.coating),
        said(&one.roughness),
        said(&one.general),
        none(&one.tightest),
        one.files.join(" "),
    ]
}

fn headed(head: &[&str]) -> Vec<String> {
    head.iter().map(|text| (*text).to_owned()).collect()
}

pub(super) fn made(pack: &Pack, order: &Order) -> String {
    let rows = pack.made.iter().map(|one| row(one, order));
    csv(std::iter::once(headed(&HEAD)).chain(rows).collect())
}

const BOUGHT: [&str; 4] = ["designation", "standard", "per machine", "total"];

fn buys(pack: &Pack, order: &Order) -> Vec<Vec<String>> {
    let rows = pack.bought.iter().map(|one| {
        let standard = one.standard.clone();
        vec![
            one.designation.clone(),
            standard.unwrap_or_else(|| "none cited".to_owned()),
            one.count.to_string(),
            total(one.count, order),
        ]
    });
    rows.collect()
}

pub(super) fn bought(pack: &Pack, order: &Order) -> String {
    let head = std::iter::once(headed(&BOUGHT));
    csv(head.chain(buys(pack, order)).collect())
}

fn table(out: &mut String, head: &[&str], rows: &[Vec<String>]) {
    out.push_str("<table><tr>");
    for text in head {
        out.line(format_args!("<th>{text}</th>"));
    }
    out.push_str("</tr>\n");
    for row in rows {
        out.push_str("<tr>");
        for (text, name) in row.iter().zip(head) {
            if *name == "files" {
                let links = text.split(' ').map(link);
                let links: Vec<String> = links.collect();
                out.line(format_args!("<td>{}</td>", links.join(" ")));
            } else {
                out.line(format_args!("<td>{}</td>", xml_escape(text)));
            }
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</table>\n");
}

fn link(file: &str) -> String {
    let file = xml_escape(file);
    let end = file.rsplit('.').next().unwrap_or_default().to_uppercase();
    format!("<a href=\"{file}\">{end}</a>")
}

fn count(order: &Order) -> String {
    order
        .quantity
        .map_or_else(|| BLANK.to_owned(), |many| many.to_string())
}

fn given(text: Option<&String>) -> &str {
    text.map_or(BLANK, String::as_str)
}

pub(super) fn page(pack: &Pack, order: &Order) -> String {
    let name = xml_escape(&pack.name);
    let mut out = format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n<title>{name}: parts to make</title>\n<style>body{{font:14px system-ui;margin:2em}}table{{border-collapse:collapse}}td,th{{border:1px solid #999;padding:3px 6px;text-align:left;vertical-align:top}}.open{{border:3px solid #000;padding:0 1em}}</style>\n<h1>{name}: parts to make</h1>\n"
    );
    out.line(format_args!(
        "<p>Machines: {}. Wanted by: {}. Deliver to: {}.</p>",
        count(order),
        xml_escape(given(order.date.as_ref())),
        xml_escape(given(order.place.as_ref()))
    ));
    if !pack.open.is_empty() {
        out.push_str("<div class=\"open\"><h2>Not complete: settle these before making</h2><ul>\n");
        for one in &pack.open {
            let line = format!("{} on {}", one.what, one.on.join(", "));
            out.line(format_args!("<li>{}</li>", xml_escape(&line)));
        }
        out.push_str("</ul></div>\n");
    }
    if !pack.assembly.is_empty() {
        let links: Vec<String> = pack.assembly.iter().map(|file| link(file)).collect();
        out.line(format_args!("<p>Assembly: {}</p>", links.join(" ")));
    }
    out.push_str("<h2>Made parts</h2>\n");
    let rows: Vec<Vec<String>> = pack.made.iter().map(|one| row(one, order)).collect();
    table(&mut out, &HEAD, &rows);
    if !pack.bought.is_empty() {
        out.push_str("<h2>Bought parts</h2>\n");
        table(&mut out, &BOUGHT, &buys(pack, order));
    }
    out.push_str("<p>Envelope is the finished size; add your own machining allowance. Mass is of the finished part. The drawing rules where a table differs.</p>\n");
    out
}

pub(super) fn letter(pack: &Pack, order: &Order) -> String {
    let mut out = String::new();
    out.line(format_args!("Request for a quote: {}", pack.name));
    out.line(format_args!(""));
    out.line(format_args!("To: {BLANK}"));
    out.line(format_args!("From: {BLANK}"));
    out.line(format_args!("Number of machines: {}", count(order)));
    out.line(format_args!("Wanted by: {}", given(order.date.as_ref())));
    out.line(format_args!("Deliver to: {}", given(order.place.as_ref())));
    out.line(format_args!(""));
    out.line(format_args!(
        "Please quote for the {} made parts in parts.csv; each has a PDF, DXF and STEP file in {DRAWINGS}/.",
        pack.made.len()
    ));
    if !pack.bought.is_empty() {
        out.line(format_args!(
            "bought.csv lists the standard parts; say which you supply and price them apart."
        ));
    }
    if !pack.assembly.is_empty() {
        out.line(format_args!(
            "Say whether you assemble the machine from the assembly drawing, and price that apart."
        ));
    }
    out.line(format_args!(
        "For each part give the unit price, any tooling or pattern cost, what you would change to make it cheaper, and the lead time."
    ));
    out.line(format_args!(
        "Say what is in the price: material, heat treatment, finish, inspection, packing, transport and tax."
    ));
    if !pack.open.is_empty() {
        out.line(format_args!(""));
        out.line(format_args!(
            "Still open on our side; quote with your assumption stated:"
        ));
        for one in &pack.open {
            out.line(format_args!("- {} on {}", one.what, one.on.join(", ")));
        }
    }
    out
}
