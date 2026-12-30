use std::collections::BTreeMap;
use std::sync::LazyLock;

use arc_compiler::eval::{EvalConfig, eval_program};

use arc_machine::{Value, plain_part};

const PROBE: &str = "use std.paper.drafting.{Asme, Iso, Tcvn, drafting}

pub part Known() {
    iso = provide { Iso } { drafting() }
    tcvn = provide { Tcvn } { drafting() }
    asme = provide { Asme } { drafting() }
}
";
const LINES: [(&str, &str, &str); 8] = [
    ("outline", "outline", ""),
    ("hidden", "hidden", "DASHED"),
    ("centre", "center", "CENTER"),
    ("thin", "thin", ""),
    ("hatching", "hatch", ""),
    ("size", "dim", ""),
    ("letters", "text", ""),
    ("frame", "frame", ""),
];
const SIDES: [&str; 4] = ["left", "top", "right", "bottom"];

type Fields = Vec<(String, Value)>;

pub(super) static KNOWN: LazyLock<BTreeMap<String, Value>> = LazyLock::new(|| {
    let find = |file: &str| {
        if file == "known.arcl" {
            Some(PROBE.to_owned())
        } else {
            arc_std::text(file).map(str::to_owned)
        }
    };
    let made = eval_program("known.arcl", "Known", &[], &find, &EvalConfig::default());
    let Some(Value::Record(fields)) = made.ok().and_then(|part| plain_part(&part)) else {
        return BTreeMap::new();
    };
    fields
        .into_iter()
        .filter_map(|(_, record)| {
            let code = record.field("code")?.text()?.to_owned();
            Some((code, unsaid(profile(&record), None)))
        })
        .collect()
});

fn some(out: &mut Fields, name: &str, value: Option<Value>) {
    out.extend(value.map(|value| (name.to_owned(), value)));
}

fn line(given: &Value, kind: &str) -> Value {
    let mut out = Fields::new();
    some(&mut out, "name", given.field("name").cloned());
    some(&mut out, "color", given.field("colour").cloned());
    some(&mut out, "width", given.field("width").cloned());
    if !kind.is_empty() {
        some(&mut out, "line", Some(Value::Text(kind.to_owned())));
        some(&mut out, "dash", given.field("dash").cloned());
    }
    Value::Record(out)
}

pub(super) fn profile(record: &Value) -> Value {
    let mut style = Fields::new();
    for name in ["text", "arrow", "pitch", "hatch"] {
        some(&mut style, name, record.field(name).cloned());
    }
    let comma = record.field("decimal").and_then(Value::text);
    some(&mut style, "comma", comma.map(|sign| Value::Flag(sign == ",")));
    let margins = match record.field("margins") {
        Some(Value::List(sizes)) => {
            let sides = SIDES.iter().map(|side| (*side).to_owned());
            Some(Value::Record(sides.zip(sizes.iter().cloned()).collect()))
        }
        _ => None,
    };
    let layers = LINES
        .iter()
        .filter_map(|(name, into, kind)| Some(((*into).to_owned(), line(record.field(name)?, kind))))
        .collect();
    let mut out = Fields::new();
    some(&mut out, "projection", record.field("projection").cloned());
    some(&mut out, "margins", margins);
    some(&mut out, "style", Some(Value::Record(style)));
    some(&mut out, "layers", Some(Value::Record(layers)));
    for name in ["font", "lean"] {
        some(&mut out, name, record.field(name).cloned());
    }
    let general = record.field("general").cloned();
    let general = general.map(|general| Value::Record(vec![("general".to_owned(), general)]));
    some(&mut out, "defaults", general);
    Value::Record(out)
}

fn unsaid(profile: Value, base: Option<&Value>) -> Value {
    let first = |value: &Value| value.text() == Some("first");
    let known = base.and_then(|base| base.field("projection")).is_some();
    match profile {
        Value::Record(mut fields) if !known => {
            fields.retain(|(name, value)| name != "projection" || !first(value));
            Value::Record(fields)
        }
        other => other,
    }
}

fn apart(base: Option<&Value>, own: &Value) -> Option<Value> {
    match (base, own) {
        (Some(Value::Record(_)), Value::Record(fields)) => {
            let left: Fields = fields
                .iter()
                .filter_map(|(name, value)| {
                    let under = base.and_then(|base| base.field(name));
                    Some((name.clone(), apart(under, value)?))
                })
                .collect();
            (!left.is_empty()).then_some(Value::Record(left))
        }
        (Some(base), own) if base == own => None,
        (_, own) => Some(own.clone()),
    }
}

pub(crate) fn told(given: Option<&Value>) -> (Option<Value>, String) {
    let general = |code: &str| {
        let known = super::lookup_key(code).and_then(|key| super::resolve_profile(key).ok());
        let words = known.as_ref().and_then(|all| all.field("defaults")?.field("general")?.text());
        words.unwrap_or("ISO 2768-mK").to_owned()
    };
    let Some(record @ Value::Record(_)) = given else {
        let code = given.and_then(Value::text).filter(|code| !code.is_empty());
        return (
            code.map(|code| Value::Text(code.to_owned())),
            general(code.unwrap_or("ISO")),
        );
    };
    let code = record.field("code").and_then(Value::text).unwrap_or("ISO");
    let words = record.field("general").and_then(Value::text);
    let words = words.map_or_else(|| general(code), str::to_owned);
    let base = super::lookup_key(code).and_then(|key| super::resolve_profile(key).ok());
    let of = Value::Text(code.to_owned());
    let standard = match apart(base.as_ref(), &unsaid(profile(record), base.as_ref())) {
        Some(Value::Record(mut own)) => {
            own.insert(0, ("of".to_owned(), of));
            Value::Record(own)
        }
        _ => of,
    };
    (Some(standard), words)
}
