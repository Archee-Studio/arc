use std::collections::BTreeMap;
use std::path::Path;

use arc_sys::fs::{Fs, NativeFs};

use crate::mcp::error::RpcError;
use crate::mcp::json::{JsonVal, parse_json};
use crate::mcp::protocol::{ToolDef, ToolOutput};
use crate::run_cli;

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Takes {
    Names,
    Name,
    Switch,
    Text,
    Number,
}

#[derive(Debug)]
struct Input {
    key: &'static str,
    flag: &'static str,
    takes: Takes,
    says: &'static str,
}

const fn input(key: &'static str, flag: &'static str, takes: Takes, says: &'static str) -> Input {
    Input { key, flag, takes, says }
}

#[derive(Debug)]
pub(crate) struct Tool {
    pub(crate) name: &'static str,
    verb: &'static str,
    says: &'static str,
    inputs: &'static [Input],
}

pub(crate) const TOOLS: [Tool; 8] = [
    Tool {
        name: "show",
        verb: "show",
        says: "Inspect a symbol, map a file/folder, or unfold a machine with revision hash and counts.",
        inputs: &[
            input("name", "", Takes::Name, "symbol name or file/folder path"),
            input("path", "", Takes::Name, "where to look for the symbol"),
            input("with", "--with", Takes::Text, "props|ir|bom|mass|ast|deps|ports|outline|docs|sig|provenance|callers|unfold"),
            input("fields", "--fields", Takes::Text, "comma-separated field projection"),
            input("sig", "--sig", Takes::Switch, "only its inputs"),
            input("ports", "--ports", Takes::Switch, "its ports"),
            input("provenance", "--provenance", Takes::Switch, "where its values come from"),
            input("callers", "--callers", Takes::Switch, "how often it is used"),
            input("docs", "--docs", Takes::Switch, "its description"),
            input("deps", "--deps", Takes::Switch, "map: what each file uses"),
            input("outline", "--outline", Takes::Switch, "map: declarations"),
            input("unfold", "--unfold", Takes::Switch, "write pages and pictures for a machine"),
            input("since", "--since", Takes::Text, "with unfold: compare against commit or older file"),
            input("out", "--out", Takes::Text, "with unfold: folder for output pages"),
        ],
    },
    Tool {
        name: "find",
        verb: "find",
        says: "Filter and search parts, parameters, ports, features, and constraints across .arcl files.",
        inputs: &[
            input("path", "", Takes::Names, "files or folders"),
            input("kind", "--kind", Takes::Text, "part|param|port|feature|require|fn|type|enum|trait|layer|test"),
            input("layer", "--layer", Takes::Text, "filter by layer name"),
            input("where", "--where", Takes::Text, "predicate such as name=wall or line>10"),
            input("filter", "--filter", Takes::Text, "substring filter"),
            input("fields", "--fields", Takes::Text, "comma-separated field projection"),
            input("limit", "--limit", Takes::Number, "maximum items to return"),
            input("offset", "--offset", Takes::Number, "pagination offset"),
            input("count-only", "--count-only", Takes::Switch, "return aggregate count only"),
        ],
    },
    Tool {
        name: "check",
        verb: "check",
        says: "Validate .arcl files for names, units, fits, lint rules, FEA, and sheet checks.",
        inputs: &[
            input("path", "", Takes::Names, "files or folders"),
            input("with", "--with", Takes::Text, "fea|sheet|rules|watertight|package"),
            input("strict-release", "--strict-release", Takes::Switch, "refuse guesses and undated citations"),
            input("package-check", "--package-check", Takes::Switch, "check each folder as one package"),
            input("fea", "--fea", Takes::Switch, "evaluate part-body require rules reading fea.*"),
            input("explain", "--explain", Takes::Text, "explain one diagnostic code"),
            input("ratchet", "--ratchet", Takes::Text, "baseline ratchet file"),
            input("limit", "--limit", Takes::Number, "maximum findings to return"),
            input("offset", "--offset", Takes::Number, "findings pagination offset"),
            input("count-only", "--count-only", Takes::Switch, "return counts without findings"),
            input("fix", "--fix", Takes::Switch, "rewrite files; alone it formats them"),
            input("dry-run", "--dry-run", Takes::Switch, "with fix: preview without writing"),
            input("body", "--body", Takes::Text, "with fix: standards body such as ISO"),
            input("code", "--code", Takes::Text, "with fix: standard code number"),
            input("edition", "--edition", Takes::Text, "with fix: edition year"),
        ],
    },
    Tool {
        name: "edit",
        verb: "edit",
        says: "Revision-safe parametric edit. Defaults to --dry-run preview; pass apply=true and revision hash to write.",
        inputs: &[
            input("path", "", Takes::Name, "target .arcl file"),
            input("e", "-e", Takes::Text, "assignment expression such as wall=6 mm"),
            input("script", "--script", Takes::Text, "path to batch assignment script"),
            input("filter", "--filter", Takes::Text, "restrict edits to matching lines or parts"),
            input("kind", "--kind", Takes::Text, "selection kind"),
            input("where", "--where", Takes::Text, "selection predicate"),
            input("with", "--with", Takes::Text, "auxiliary edit spec"),
            input("revision", "--revision", Takes::Text, "optimistic concurrency hash from show/find"),
            input("dry-run", "--dry-run", Takes::Switch, "preview diff without writing (default)"),
            input("apply", "--apply", Takes::Switch, "commit edits atomically"),
            input("out", "--out", Takes::Text, "write result to a new path instead of in place"),
        ],
    },
    Tool {
        name: "build",
        verb: "build",
        says: "Compile, export, import (--to arcl), or render drawings, solids, and data.",
        inputs: &[
            input("path", "", Takes::Names, "input file(s)"),
            input("to", "--to", Takes::Text, "target format such as png,pdf,step,stl,glb,dxf,air,arcl"),
            input("emit", "--emit", Takes::Text, "comma-separated output formats"),
            input("into", "--into", Takes::Text, "single output file; ending selects format"),
            input("out", "--out", Takes::Text, "output file or directory"),
            input("out-dir", "--out-dir", Takes::Text, "output directory"),
            input("release", "--release", Takes::Switch, "refuse a drawing with faults"),
            input("focus", "--focus", Takes::Text, "zoom the picture on one part"),
            input("focus-width", "--focus-width", Takes::Number, "zoomed picture width in pixels"),
            input("profile", "--profile", Takes::Text, "dev or release"),
            input("drawing-backend", "--drawing-backend", Takes::Text, "builtin, cadaver, or auto"),
            input("with", "--with", Takes::Text, "auxiliary build spec"),
            input("dry-run", "--dry-run", Takes::Switch, "with --to arcl: preview import without writing"),
            input("report", "--report", Takes::Switch, "with --to arcl: include detailed report"),
        ],
    },
    Tool {
        name: "diff",
        verb: "diff",
        says: "Compare two .arcl revisions for semantic, tolerance, BOM, and geometric delta (0/0/0 lossless proof).",
        inputs: &[
            input("before", "", Takes::Name, "before .arcl file"),
            input("after", "", Takes::Name, "after .arcl file"),
            input("strict", "--strict", Takes::Switch, "exit 3 on breaking changes"),
            input("with", "--with", Takes::Text, "auxiliary diff spec"),
            input("fields", "--fields", Takes::Text, "comma-separated field projection"),
            input("limit", "--limit", Takes::Number, "maximum changes to return"),
            input("offset", "--offset", Takes::Number, "pagination offset"),
            input("count-only", "--count-only", Takes::Switch, "return counts only"),
        ],
    },
    Tool {
        name: "run",
        verb: "run",
        says: "Run proofs (--with prove), FEA (--with fea), scripts (--script/-e), viewer, or stdio servers.",
        inputs: &[
            input("path", "", Takes::Name, "target .arcl file or directory"),
            input("with", "--with", Takes::Text, "prove|fea|viewer|lsp|mcp"),
            input("script", "--script", Takes::Text, "script file path"),
            input("e", "-e", Takes::Text, "inline expression"),
            input("filter", "--filter", Takes::Text, "filter properties or tests"),
            input("dry-run", "--dry-run", Takes::Switch, "preview execution"),
            input("apply", "--apply", Takes::Switch, "commit side effects"),
            input("out", "--out", Takes::Text, "output directory or file"),
            input("port", "--port", Takes::Number, "viewer HTTP port"),
            input("knobs", "--knobs", Takes::Text, "viewer knobs directory"),
        ],
    },
    Tool {
        name: "test",
        verb: "test",
        says: "Run tests, proofs, clash, assembly order, and motion checks.",
        inputs: &[
            input("path", "", Takes::Names, "files or folders"),
            input("filter", "--filter", Takes::Text, "only tests whose name holds this text"),
            input("seed", "--seed", Takes::Number, "seed for generated values"),
            input("replay", "--replay", Takes::Text, "replay token from a prior run"),
            input("x", "-x", Takes::Switch, "stop at first failure"),
            input("export-lean", "--export-lean", Takes::Text, "folder for Lean proofs"),
            input("fea", "--fea", Takes::Switch, "also run FEA strength checks"),
            input("clearance-mm", "--clearance-mm", Takes::Number, "minimum clearance between parts"),
            input("max-bodies", "--max-bodies", Takes::Number, "maximum solids to compare"),
        ],
    },
];

fn typed(name: &str) -> JsonVal {
    JsonVal::obj_from([("type", JsonVal::from(name))])
}

impl Input {
    fn schema(&self) -> JsonVal {
        let mut one = match self.takes {
            Takes::Names => typed("array"),
            Takes::Name | Takes::Text => typed("string"),
            Takes::Switch => typed("boolean"),
            Takes::Number => typed("number"),
        };
        if let JsonVal::Obj(map) = &mut one {
            let _ = map.insert("description".to_owned(), JsonVal::from(self.says));
            if self.takes == Takes::Names {
                let _ = map.insert("items".to_owned(), typed("string"));
            }
        }
        one
    }

    fn write(&self, value: &JsonVal, flags: &mut Vec<String>, names: &mut Vec<String>) -> Result<(), RpcError> {
        let wrong = |what: &str| Err(RpcError::invalid_params(format!("`{}` takes {what}", self.key)));
        let mut flag = |text: String| {
            if self.flag.starts_with("--") {
                flags.push(format!("{}={text}", self.flag));
            } else {
                flags.push(self.flag.to_owned());
                flags.push(text);
            }
        };
        match (self.takes, value) {
            (_, JsonVal::Null) | (Takes::Switch, JsonVal::Bool(false)) => {}
            (Takes::Switch, JsonVal::Bool(true)) => flags.push(self.flag.to_owned()),
            (Takes::Names | Takes::Name, JsonVal::Str(one)) => names.push(one.clone()),
            (Takes::Names, JsonVal::Arr(all)) => {
                for one in all {
                    match one {
                        JsonVal::Str(one) => names.push(one.clone()),
                        _ => return wrong("a list of texts"),
                    }
                }
            }
            (Takes::Text, JsonVal::Str(text)) => flag(text.clone()),
            (Takes::Number, JsonVal::Int(number)) => flag(number.to_string()),
            (Takes::Number, JsonVal::Float(number)) => flag(number.to_string()),
            (Takes::Names, _) => return wrong("a list of texts"),
            (Takes::Name | Takes::Text, _) => return wrong("a text"),
            (Takes::Switch, _) => return wrong("true or false"),
            (Takes::Number, _) => return wrong("a number"),
        }
        Ok(())
    }
}

impl Tool {
    pub(crate) fn def(&self) -> ToolDef {
        let inputs = self.inputs.iter().map(|one| (one.key.to_owned(), one.schema()));
        ToolDef {
            name: self.name.to_owned(),
            description: self.says.to_owned(),
            input_schema: JsonVal::obj_from([
                ("additionalProperties", JsonVal::Bool(false)),
                ("properties", JsonVal::Obj(inputs.collect())),
                ("type", JsonVal::from("object")),
            ]),
        }
    }

    pub(crate) fn command(&self, given: &BTreeMap<String, JsonVal>) -> Result<Vec<String>, RpcError> {
        if let Some(key) = given.keys().find(|key| !self.inputs.iter().any(|one| one.key == *key)) {
            let known: Vec<&str> = self.inputs.iter().map(|one| one.key).collect();
            let known = known.join("`, `");
            return Err(RpcError::invalid_params(format!("`{}` has no `{key}`; it takes `{known}`", self.name)));
        }
        let (mut flags, mut names) = (Vec::new(), Vec::new());
        for one in self.inputs {
            if let Some(value) = given.get(one.key) {
                one.write(value, &mut flags, &mut names)?;
            }
        }
        if self.verb == "build"
            && !given.contains_key("emit")
            && !given.contains_key("to")
            && !given.contains_key("into")
        {
            flags.push("--to=png".to_owned());
        }
        let mut out = vec!["--json".to_owned(), self.verb.to_owned()];
        out.extend(flags);
        out.push("--".to_owned());
        out.extend(names);
        Ok(out)
    }

    pub(crate) fn run(&self, root: &Path, given: &BTreeMap<String, JsonVal>) -> Result<ToolOutput, RpcError> {
        let command = self.command(given)?;
        let mut fs = NativeFs::new(root).map_err(|err| RpcError::internal_error(err.to_string()))?;
        let answer = run_cli(&command, &mut fs);
        let text = if answer.stdout.is_empty() { answer.stderr } else { answer.stdout };
        let structured = parse_json(&text).unwrap_or(JsonVal::Null);
        let pictures = pictures(&fs, &structured);
        Ok(ToolOutput {
            text,
            structured,
            pictures,
            is_error: answer.exit_code != 0,
        })
    }
}

fn pictures(fs: &dyn Fs, answer: &JsonVal) -> Vec<String> {
    let made = answer.get("artifacts").and_then(JsonVal::as_arr).unwrap_or_default();
    made.iter()
        .filter_map(|one| one.get_str("path"))
        .filter(|path| path.ends_with(".png"))
        .filter_map(|path| Some(base64(&fs.read(path).ok()?)))
        .collect()
}

fn base64(bytes: &[u8]) -> String {
    let letter = |bits: u32| {
        let at = usize::try_from(bits & 63).unwrap_or(0);
        char::from(LETTERS.get(at).copied().unwrap_or(b'A'))
    };
    let mut out = String::with_capacity(bytes.len().div_ceil(3).saturating_mul(4));
    for three in bytes.chunks(3) {
        let at = |index: usize| u32::from(three.get(index).copied().unwrap_or(0));
        let word = (at(0) << 16) | (at(1) << 8) | at(2);
        out.push(letter(word >> 18));
        out.push(letter(word >> 12));
        out.push(if three.len() > 1 { letter(word >> 6) } else { '=' });
        out.push(if three.len() > 2 { letter(word) } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests;
