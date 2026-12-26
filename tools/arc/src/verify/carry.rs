use std::path::Path;

use arc_syntax::Lines as _;

use crate::folder::find;
use crate::gap::pull::{carries, written};

pub(crate) fn carry(file: &str, part: Option<&str>) -> Result<String, String> {
    let Ok((design, _)) = find::build(file, part) else {
        return Ok(String::new());
    };
    let mut out = String::new();
    for one in carries(&design) {
        let at = Path::new(&one.file);
        if one.file != file && !Path::new(file).ends_with(at) {
            continue;
        }
        let Some(text) = find::file(file) else {
            continue;
        };
        let Some(changed) = written(&text, &one) else {
            continue;
        };
        let neat = arc_syntax::format(&arc_syntax::Source::new(file, changed));
        arc_syntax::keep(file, neat.as_bytes()).map_err(|err| format!("{file}: {err}\n"))?;
        out.line(format_args!("{}", one.said));
    }
    Ok(out)
}
