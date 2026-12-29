use std::collections::{BTreeMap, BTreeSet};

use arc_compiler::syntax::{ItemKind, parse};

use crate::mcp::analysis::reject_unknown;
use crate::mcp::error::{McpError, RpcError};
use crate::mcp::json::JsonVal;
use crate::mcp::protocol::{McpServer, ToolDef, ToolOutput};
use crate::mcp::sig_fmt::collect_item_norm_refs;

const DEFAULT_LIMIT: usize = 50;
const MAX_LIMIT: i64 = 200;

struct McadModule {
    path: &'static str,
    branch: &'static str,
    standards: &'static [&'static str],
    summary: &'static str,
}

const MCAD_MODULES: &[McadModule] = &[
    McadModule {
        path: "std/mcad/bearings/bearing.arcl",
        branch: "bearings",
        standards: &["ISO 281", "ISO 15", "ISO 355"],
        summary: "Rolling bearing load ratings, L10 life, and envelope checks.",
    },
    McadModule {
        path: "std/mcad/bearings/rolling.arcl",
        branch: "bearings",
        standards: &["ISO 15", "ISO 104", "ISO 355", "GOST 8338"],
        summary: "Catalog rolling bearings by designation with solid geometry.",
    },
    McadModule {
        path: "std/mcad/drives/belt.arcl",
        branch: "transmission",
        standards: &["ISO 4183", "ISO 22", "ISO 9982", "TCVN 2332"],
        summary: "Flat, V-belt, and synchronous belt drives.",
    },
    McadModule {
        path: "std/mcad/drives/bevel.arcl",
        branch: "transmission",
        standards: &["ISO 23509", "ISO 2203", "GOST 13754"],
        summary: "Straight and spiral bevel gear pairs.",
    },
    McadModule {
        path: "std/mcad/drives/chain.arcl",
        branch: "transmission",
        standards: &["ISO 606"],
        summary: "Roller chains and sprocket pitch geometry.",
    },
    McadModule {
        path: "std/mcad/drives/coupling.arcl",
        branch: "couplings",
        standards: &["DIN 740-1", "ISO 286-2"],
        summary: "Rigid flange, elastic jaw, and elastic pin shaft couplings.",
    },
    McadModule {
        path: "std/mcad/drives/elastic_coupling.arcl",
        branch: "couplings",
        standards: &["ISO 286-2", "ARC REDUCER-1"],
        summary: "Catalog elastic pin coupling table (6.3 to 2000 Nm).",
    },
    McadModule {
        path: "std/mcad/drives/flange.arcl",
        branch: "couplings",
        standards: &["ASME B16.5", "ISO 7005"],
        summary: "Bolted shaft and pipe flange joints.",
    },
    McadModule {
        path: "std/mcad/drives/gear.arcl",
        branch: "transmission",
        standards: &["ISO 53", "ISO 2203", "ISO 6336-2", "TCVN 1065"],
        summary: "Spur and helical involute gear pairs.",
    },
    McadModule {
        path: "std/mcad/drives/planetary.arcl",
        branch: "transmission",
        standards: &["ISO 6336-2"],
        summary: "Epicyclic planetary gear train ratios and assembly checks.",
    },
    McadModule {
        path: "std/mcad/drives/worm.arcl",
        branch: "transmission",
        standards: &["ISO 10828", "ISO 2203", "GOST 19672"],
        summary: "Worm shafts and mating worm wheel drives.",
    },
    McadModule {
        path: "std/mcad/fasteners/bolt.arcl",
        branch: "fasteners",
        standards: &["ISO 4014", "ISO 4017", "ISO 4762", "ISO 898-1", "TCVN 1892"],
        summary: "Metric hex and socket bolts (M3..M36) with thread data.",
    },
    McadModule {
        path: "std/mcad/fasteners/hole.arcl",
        branch: "holes",
        standards: &["ISO 273", "ISO 6410-1", "GOST 10549"],
        summary: "Round clearance and blind tapped holes for face joins.",
    },
    McadModule {
        path: "std/mcad/fasteners/key.arcl",
        branch: "shaft_parts",
        standards: &["ISO 2491", "ISO 3912", "TCVN 2261", "GOST 23360"],
        summary: "Parallel and Woodruff keys with shaft keyway checks.",
    },
    McadModule {
        path: "std/mcad/fasteners/locknut.arcl",
        branch: "shaft_parts",
        standards: &["DIN 981", "ISO 2982-2"],
        summary: "Bearing shaft retention locknuts and lock washers.",
    },
    McadModule {
        path: "std/mcad/fasteners/nut.arcl",
        branch: "fasteners",
        standards: &["ISO 4032", "DIN 439", "TCVN 1905", "GOST 5915"],
        summary: "Metric hex nuts and thin jam nuts (M3..M36).",
    },
    McadModule {
        path: "std/mcad/fasteners/pin.arcl",
        branch: "casing_accessories",
        standards: &["ISO 2339", "ISO 8734", "ISO 2338", "GOST 3129"],
        summary: "Taper locating pins (1:50) and hardened dowel pins.",
    },
    McadModule {
        path: "std/mcad/fasteners/retaining_ring.arcl",
        branch: "shaft_parts",
        standards: &["DIN 471", "DIN 472", "GOST 13942", "GOST 13943"],
        summary: "External shaft and internal bore circlip retaining rings.",
    },
    McadModule {
        path: "std/mcad/fasteners/spline.arcl",
        branch: "shaft_parts",
        standards: &["ISO 14", "ISO 4156-1", "TCVN 2324", "GOST 1139"],
        summary: "Straight-sided and involute shaft splines.",
    },
    McadModule {
        path: "std/mcad/fasteners/spring.arcl",
        branch: "fasteners",
        standards: &["ISO 2162-1", "SAE HS-795"],
        summary: "Helical compression, extension, and torsion springs.",
    },
    McadModule {
        path: "std/mcad/fasteners/washer.arcl",
        branch: "fasteners",
        standards: &["ISO 7089", "DIN 127", "TCVN 130", "GOST 11371"],
        summary: "Plain flat and split spring lock washers (M3..M36).",
    },
    McadModule {
        path: "std/mcad/fittings.arcl",
        branch: "casing_accessories",
        standards: &[
            "ISO 228-1",
            "DIN 910",
            "DIN 906",
            "DIN 3017",
            "DIN 71412",
            "GOST 12851",
            "GOST 12202",
            "GOST 6111",
            "GOST 19853",
            "ARC REDUCER-1",
        ],
        summary: "Breather plug, drain plugs, gaskets, dipstick, sight glass, inspection cover, grease nipple, and oil flinger ring.",
    },
    McadModule {
        path: "std/mcad/hardware.arcl",
        branch: "casing_accessories",
        standards: &["DIN 580", "ISO 3266", "GOST 4751", "TCVN 1890", "GOST 14734", "DIN 5406"],
        summary: "Lifting eyebolt, open and closed bearing caps, bearing sleeve, and shaft end retention plate.",
    },
    McadModule {
        path: "std/mcad/material.arcl",
        branch: "materials",
        standards: &["ISO 683-1", "TCVN 1766"],
        summary: "Engineering material properties and allowable stresses.",
    },
    McadModule {
        path: "std/mcad/mechanisms.arcl",
        branch: "mechanisms",
        standards: &["ISO 128-40"],
        summary: "Linkages, cams, and standard mechanical motion primitives.",
    },
    McadModule {
        path: "std/mcad/mesh.arcl",
        branch: "mesh",
        standards: &["ISO 10303"],
        summary: "Mesh quality and manifold geometry definitions.",
    },
    McadModule {
        path: "std/mcad/seals/seal.arcl",
        branch: "seals_lubrication",
        standards: &["ISO 6194-1", "DIN 3760", "ISO 3601-1", "ISO 3601-2", "GOST 8752"],
        summary: "Rotary shaft lip seals and static or dynamic O-ring glands.",
    },
    McadModule {
        path: "std/mcad/shape.arcl",
        branch: "primitives",
        standards: &["ISO 128-40"],
        summary: "Basic solids: cylinder, tube, cone, block, extrude, revolve, sweep, fillet, chamfer, involute.",
    },
    McadModule {
        path: "std/mcad/tolerance.arcl",
        branch: "fits",
        standards: &["ISO 286-1", "ISO 286-2", "TCVN 2244"],
        summary: "ISO limits, fits, IT grades, and shaft/hole tolerance helpers.",
    },
];

struct CatalogItem {
    kind: &'static str,
    domain: &'static str,
    branch: String,
    path: String,
    name: String,
    summary: String,
    standards: Vec<String>,
    loaded: bool,
}

impl CatalogItem {
    fn matches(&self, query: &str, domain: &str, standard: &str) -> bool {
        if domain != "all" && self.domain != domain {
            return false;
        }
        if !standard.is_empty()
            && !self
                .standards
                .iter()
                .any(|s| s.to_ascii_lowercase().contains(standard))
            && !self.path.to_ascii_lowercase().contains(standard)
            && !self.name.to_ascii_lowercase().contains(standard)
        {
            return false;
        }
        if query.is_empty() {
            return true;
        }
        self.name.to_ascii_lowercase().contains(query)
            || self.path.to_ascii_lowercase().contains(query)
            || self.branch.to_ascii_lowercase().contains(query)
            || self.domain.to_ascii_lowercase().contains(query)
            || self.summary.to_ascii_lowercase().contains(query)
            || self
                .standards
                .iter()
                .any(|s| s.to_ascii_lowercase().contains(query))
    }

    fn to_json(&self) -> JsonVal {
        let stds = self
            .standards
            .iter()
            .map(|s| JsonVal::Str(s.clone()))
            .collect::<Vec<JsonVal>>();
        JsonVal::obj_from([
            ("branch", JsonVal::Str(self.branch.clone())),
            ("domain", JsonVal::from(self.domain)),
            ("kind", JsonVal::from(self.kind)),
            ("loaded", JsonVal::Bool(self.loaded)),
            ("name", JsonVal::Str(self.name.clone())),
            ("path", JsonVal::Str(self.path.clone())),
            ("standards", JsonVal::Arr(stds)),
            ("summary", JsonVal::Str(self.summary.clone())),
        ])
    }
}

pub(crate) fn register_catalog_tools(server: &mut McpServer) -> Result<(), McpError> {
    server.register_tool(
        ToolDef {
            name: "arc_catalog".to_owned(),
            description:
                "Search standard mechanical parts and norm packs in std/mcad/ and std/norms/"
                    .to_owned(),
            input_schema: schema_catalog(),
        },
        tool_arc_catalog,
    )
}

fn schema_catalog() -> JsonVal {
    let domain_enum = ["all", "mcad", "norms"]
        .into_iter()
        .map(JsonVal::from)
        .collect::<Vec<JsonVal>>();
    let props = JsonVal::obj_from([
        (
            "domain",
            JsonVal::obj_from([
                ("enum", JsonVal::Arr(domain_enum)),
                ("type", JsonVal::from("string")),
            ]),
        ),
        (
            "limit",
            JsonVal::obj_from([
                ("maximum", JsonVal::Int(MAX_LIMIT)),
                ("minimum", JsonVal::Int(1)),
                ("type", JsonVal::from("integer")),
            ]),
        ),
        (
            "query",
            JsonVal::obj_from([("type", JsonVal::from("string"))]),
        ),
        (
            "standard",
            JsonVal::obj_from([("type", JsonVal::from("string"))]),
        ),
    ]);
    JsonVal::obj_from([
        ("additionalProperties", JsonVal::Bool(false)),
        ("properties", props),
        ("type", JsonVal::from("object")),
    ])
}

fn optional_str_arg<'a>(
    args: &'a BTreeMap<String, JsonVal>,
    field: &str,
) -> Result<&'a str, RpcError> {
    match args.get(field) {
        None | Some(JsonVal::Null) => Ok(""),
        Some(JsonVal::Str(s)) => Ok(s.as_str()),
        Some(_) => Err(RpcError::invalid_params(format!(
            "argument '{field}' must be a string"
        ))),
    }
}

fn optional_limit_arg(args: &BTreeMap<String, JsonVal>) -> Result<usize, RpcError> {
    match args.get("limit") {
        None | Some(JsonVal::Null) => Ok(DEFAULT_LIMIT),
        Some(JsonVal::Int(n)) if (1..=MAX_LIMIT).contains(n) => usize::try_from(*n)
            .map_err(|_err| RpcError::invalid_params("argument 'limit' out of range".to_owned())),
        Some(_) => Err(RpcError::invalid_params(format!(
            "argument 'limit' must be an integer between 1 and {MAX_LIMIT}"
        ))),
    }
}

fn collect_mcad_items(out: &mut Vec<CatalogItem>) {
    for entry in MCAD_MODULES {
        let mut standards: BTreeSet<String> =
            entry.standards.iter().map(|s| (*s).to_owned()).collect();
        let loaded_src = arc_std::text(entry.path);
        let loaded = loaded_src.is_some();
        if let Some(source) = loaded_src {
            let parsed = parse(source);
            for item in &parsed.file.items {
                collect_item_norm_refs(item, &mut standards);
            }
            let std_list: Vec<String> = standards.iter().cloned().collect();
            for item in &parsed.file.items {
                if !item.is_pub() {
                    continue;
                }
                let (kind, name) = match &item.kind {
                    ItemKind::Part(d) => ("part", d.name.clone()),
                    ItemKind::Fn(d) => ("fn", d.name.clone()),
                    ItemKind::Port(d) => ("port", d.name.clone()),
                    ItemKind::Enum(d) => ("enum", d.name.clone()),
                    _ => continue,
                };
                out.push(CatalogItem {
                    kind,
                    domain: "mcad",
                    branch: entry.branch.to_owned(),
                    path: entry.path.to_owned(),
                    name,
                    summary: entry.summary.to_owned(),
                    standards: std_list.clone(),
                    loaded: true,
                });
            }
        }
        out.push(CatalogItem {
            kind: "module",
            domain: "mcad",
            branch: entry.branch.to_owned(),
            path: entry.path.to_owned(),
            name: module_stem(entry.path).to_owned(),
            summary: entry.summary.to_owned(),
            standards: standards.into_iter().collect(),
            loaded,
        });
    }
}

fn collect_norm_items(out: &mut Vec<CatalogItem>) {
    let mut file_codes: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for entry in arc_std::norms::all_entries() {
        for std_ref in entry.refs {
            file_codes
                .entry(std_ref.file)
                .or_default()
                .insert(std_ref.code.to_owned());
            out.push(CatalogItem {
                kind: "norm_ref",
                domain: "norms",
                branch: std_ref.pack.code().to_ascii_lowercase(),
                path: std_ref.file.to_owned(),
                name: std_ref.code.to_owned(),
                summary: std_ref.title.to_owned(),
                standards: vec![std_ref.code.to_owned(), std_ref.pack.code().to_owned()],
                loaded: true,
            });
        }
    }
    for &(path, _) in arc_std::norms::all() {
        let pack = norm_pack_from_path(path);
        let mut codes: BTreeSet<String> = file_codes
            .get(path)
            .cloned()
            .unwrap_or_default();
        if !pack.is_empty() {
            codes.insert(pack.to_ascii_uppercase());
        }
        out.push(CatalogItem {
            kind: "norm_module",
            domain: "norms",
            branch: pack.to_owned(),
            path: path.to_owned(),
            name: module_stem(path).to_owned(),
            summary: format!("Norm pack module ({})", pack.to_ascii_uppercase()),
            standards: codes.into_iter().collect(),
            loaded: true,
        });
    }
}

fn module_stem(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(".arcl").unwrap_or(file)
}

fn norm_pack_from_path(path: &str) -> &str {
    path.strip_prefix("std/norms/")
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("norms")
}

fn tool_arc_catalog(args: &BTreeMap<String, JsonVal>) -> Result<ToolOutput, RpcError> {
    reject_unknown(args, &["query", "domain", "standard", "limit"])?;
    let raw_query = optional_str_arg(args, "query")?.trim();
    let raw_domain = optional_str_arg(args, "domain")?.trim();
    let raw_standard = optional_str_arg(args, "standard")?.trim();
    let limit = optional_limit_arg(args)?;

    let domain = if raw_domain.is_empty() {
        "all".to_owned()
    } else {
        raw_domain.to_ascii_lowercase()
    };
    if domain != "all" && domain != "mcad" && domain != "norms" {
        return Err(RpcError::invalid_params(format!(
            "unknown domain '{raw_domain}' (expected all|mcad|norms)"
        )));
    }

    let query = raw_query.to_ascii_lowercase();
    let standard = raw_standard.to_ascii_lowercase();

    let mut all_items = Vec::new();
    if domain == "all" || domain == "mcad" {
        collect_mcad_items(&mut all_items);
    }
    if domain == "all" || domain == "norms" {
        collect_norm_items(&mut all_items);
    }

    let mut matched: Vec<CatalogItem> = all_items
        .into_iter()
        .filter(|item| item.matches(&query, &domain, &standard))
        .collect();
    matched.sort_by(|a, b| {
        a.domain
            .cmp(b.domain)
            .then_with(|| a.kind.cmp(b.kind))
            .then_with(|| a.path.cmp(&b.path))
            .then_with(|| a.name.cmp(&b.name))
    });

    let total = i64::try_from(matched.len()).unwrap_or(i64::MAX);
    matched.truncate(limit);
    let count = i64::try_from(matched.len()).unwrap_or(i64::MAX);
    let items_json = matched.iter().map(CatalogItem::to_json).collect();

    let body = JsonVal::obj_from([
        ("count", JsonVal::Int(count)),
        ("domain", JsonVal::Str(domain)),
        ("items", JsonVal::Arr(items_json)),
        ("ok", JsonVal::Bool(true)),
        ("query", JsonVal::Str(raw_query.to_owned())),
        ("standard", JsonVal::Str(raw_standard.to_owned())),
        ("total", JsonVal::Int(total)),
    ]);
    ToolOutput::ok(body)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::tool_arc_catalog;
    use crate::mcp::json::JsonVal;

    fn check(ok: bool, msg: &str) -> Result<(), String> {
        if ok { Ok(()) } else { Err(msg.to_owned()) }
    }

    #[test]
    fn catalog_searches_mcad_and_norms_and_validates_args() -> Result<(), String> {
        let mut q = BTreeMap::new();
        q.insert("query".to_owned(), JsonVal::from("breather"));
        q.insert("domain".to_owned(), JsonVal::from("mcad"));
        let res = tool_arc_catalog(&q).map_err(|e| e.message)?;
        check(!res.is_error, "breather search succeeds")?;
        check(
            res.structured.get_i64("total").unwrap_or(0) >= 1,
            "breather matches fittings module",
        )?;

        let mut s = BTreeMap::new();
        s.insert("standard".to_owned(), JsonVal::from("TCVN"));
        s.insert("domain".to_owned(), JsonVal::from("norms"));
        s.insert("limit".to_owned(), JsonVal::Int(5));
        let norm_res = tool_arc_catalog(&s).map_err(|e| e.message)?;
        check(!norm_res.is_error, "tcvn norm search succeeds")?;
        check(
            norm_res.structured.get_i64("count").unwrap_or(0) <= 5,
            "limit caps returned count",
        )?;
        check(
            norm_res.structured.get_i64("total").unwrap_or(0) >= 1,
            "tcvn matches norm entries",
        )?;

        let mut bad_dom = BTreeMap::new();
        bad_dom.insert("domain".to_owned(), JsonVal::from("invalid"));
        check(tool_arc_catalog(&bad_dom).is_err(), "rejects bad domain")?;

        let mut bad_lim = BTreeMap::new();
        bad_lim.insert("limit".to_owned(), JsonVal::Int(0));
        check(tool_arc_catalog(&bad_lim).is_err(), "rejects zero limit")?;

        let mut extra = BTreeMap::new();
        extra.insert("bogus".to_owned(), JsonVal::from("x"));
        check(tool_arc_catalog(&extra).is_err(), "rejects unknown arg")?;
        Ok(())
    }
}
