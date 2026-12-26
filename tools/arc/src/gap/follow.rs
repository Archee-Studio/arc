use std::path::Path;

use arc_design::{Design, Library, Value, design};
use arc_drawing::{How, Standard};
use arc_syntax::Lines as _;

use crate::Outcome;
use crate::lift;

const HEAD: &str = "arc 0.1.0\n\npart sheet {\n";

fn read(file: &str) -> Result<Standard, String> {
    arc_drawing::standard(Path::new(file)).map_err(|err| {
        format!(
            "{err}\n    fix: give a DXF or DWG drawing to follow, or a standard such as \"ISO\"\n"
        )
    })
}

pub(crate) fn shown(file: &str) -> Outcome {
    let found = read(file)?;
    let mut out = String::new();
    for row in &found.found {
        let how = match row.how {
            How::Read => "read",
            How::Measured => "measured",
            How::Missing => "not found",
        };
        out.line(format_args!("{how:<10} {}: {}", row.what, row.value));
    }
    out.line(format_args!("\nput this in the part you draw, or write cad = {{ standard = {file:?} }}; change any value in its line:"));
    out.push_str(&found.block);
    Ok((out, true))
}

fn record(file: &str) -> Result<Value, String> {
    let text = format!("{HEAD}{}}}\n", read(file)?.block);
    let wrong = || format!("{file} gave settings Arc cannot read back\n");
    let library = Library::load("sheet.arcl", &|_| Some(text.clone()))
        .ok()
        .ok_or_else(wrong)?;
    let (found, _) = design(&library, None).ok().ok_or_else(wrong)?;
    found.root.fact("cad").cloned().ok_or_else(wrong)
}

pub(crate) fn followed(design: &mut Design) -> Result<(), String> {
    let given = design.root.hint("cad", "standard");
    let asked = given.and_then(|value| value.text().or_else(|| value.field("of")?.text()));
    let Some(asked) = asked.filter(|asked| lift::drawn(asked)) else {
        return Ok(());
    };
    let folder = Path::new(&design.file).parent().unwrap_or(Path::new(""));
    let Value::Record(mut fields) = record(&folder.join(asked).to_string_lossy())? else {
        return Ok(());
    };
    if let Some(Value::Record(own)) = given {
        for (name, value) in own.iter().filter(|(name, _)| name != "of") {
            fields.retain(|(known, _)| known != name);
            fields.push((name.clone(), value.clone()));
        }
    }
    let cad = design.root.facts.iter_mut().find(|fact| fact.name == "cad");
    if let Some(Value::Record(cad)) = cad.map(|fact| &mut fact.value)
        && let Some((_, value)) = cad.iter_mut().find(|(name, _)| name == "standard")
    {
        *value = Value::Record(fields);
    }
    Ok(())
}
