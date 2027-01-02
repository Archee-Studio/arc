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

pub(crate) const TOOLS: [Tool; 5] = [
    Tool {
        name: "arc_build",
        verb: "build",
        says: "Build a .arcl file into drawings, solids and data, and return the picture. Without `emit` or `into` it makes a png.",
        inputs: &[
            input("path", "", Takes::Names, "the .arcl file"),
            input("emit", "--emit", Takes::Text, "formats, separated by commas, such as png,pdf,step"),
            input("into", "--into", Takes::Text, "one output file; its ending says the format"),
            input("out-dir", "--out-dir", Takes::Text, "folder for the output"),
            input("release", "--release", Takes::Switch, "refuse a drawing with faults"),
            input("focus", "--focus", Takes::Text, "zoom the picture on one part"),
            input("focus-width", "--focus-width", Takes::Number, "width of the zoomed picture in pixels"),
            input("profile", "--profile", Takes::Text, "dev or release"),
            input("drawing-backend", "--drawing-backend", Takes::Text, "builtin, cadaver or auto"),
        ],
    },
    Tool {
        name: "arc_check",
        verb: "check",
        says: "Read .arcl files and say what is wrong, with line and column: names, inputs, units, layers, citations. Run it after every edit.",
        inputs: &[
            input("path", "", Takes::Names, "files or folders"),
            input("strict-release", "--strict-release", Takes::Switch, "also refuse guesses and undated citations"),
            input("package-check", "--package-check", Takes::Switch, "check each folder as one package"),
            input("fea", "--fea", Takes::Switch, "also evaluate part-body require rules that read fea.*"),
            input("explain", "--explain", Takes::Text, "explain one error code instead"),
            input("ratchet", "--ratchet", Takes::Text, "file with the number of findings allowed"),
            input("fix", "--fix", Takes::Switch, "rewrite the files: alone it formats them"),
            input("dry-run", "--dry-run", Takes::Switch, "with fix: change nothing, say what would change"),
            input("body", "--body", Takes::Text, "with fix: the body of a standard, such as ISO"),
            input("code", "--code", Takes::Text, "with fix: the number of the standard"),
            input("edition", "--edition", Takes::Text, "with fix: the year to write in its citations"),
        ],
    },
    Tool {
        name: "arc_guide",
        verb: "guide",
        says: "Read one page of the Arc guide. Without a topic it lists the topics; start with `part`.",
        inputs: &[input("topic", "", Takes::Name, "the topic")],
    },
    Tool {
        name: "arc_show",
        verb: "show",
        says: "Find a part, function or type in the files or in std and show its inputs, or map a file or folder. With `unfold` it shows a machine being put together, or with `since` what differs from a saved version: read `pages.json` in the folder it names, then the pictures it lists.",
        inputs: &[
            input("name", "", Takes::Name, "a name such as `cylinder`, or a file or folder to map"),
            input("path", "", Takes::Name, "where to look for the name"),
            input("sig", "--sig", Takes::Switch, "only its inputs"),
            input("ports", "--ports", Takes::Switch, "its ports"),
            input("provenance", "--provenance", Takes::Switch, "where its values come from"),
            input("callers", "--callers", Takes::Switch, "how often it is used"),
            input("docs", "--docs", Takes::Switch, "its description"),
            input("deps", "--deps", Takes::Switch, "map: what each file uses"),
            input("outline", "--outline", Takes::Switch, "map: the declarations"),
            input("unfold", "--unfold", Takes::Switch, "name is a .arcl file: write a page and a picture for each thing it places"),
            input("since", "--since", Takes::Text, "with unfold: only what differs from this commit, branch, tag or older .arcl file"),
            input("out", "--out", Takes::Text, "with unfold: folder for the pages"),
        ],
    },
    Tool {
        name: "arc_test",
        verb: "test",
        says: "Run the tests and proofs of .arcl files. With one file it also checks clashes, assembly order and motion.",
        inputs: &[
            input("path", "", Takes::Names, "files or folders"),
            input("filter", "--filter", Takes::Text, "only tests whose name holds this text"),
            input("seed", "--seed", Takes::Number, "seed of the generated values"),
            input("replay", "--replay", Takes::Text, "token of a failed run, to run it again"),
            input("x", "-x", Takes::Switch, "stop at the first failure"),
            input("export-lean", "--export-lean", Takes::Text, "folder for the proofs in Lean"),
            input("fea", "--fea", Takes::Switch, "also compute strength"),
            input("clearance-mm", "--clearance-mm", Takes::Number, "least gap between parts"),
            input("max-bodies", "--max-bodies", Takes::Number, "most solids to compare"),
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
        let mut flag = |text: String| flags.push(format!("{}={text}", self.flag));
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
        if self.verb == "build" && !given.contains_key("emit") && !given.contains_key("into") {
            flags.push("--emit=png".to_owned());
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
        let structured = parse_json(&answer.stdout).unwrap_or(JsonVal::Null);
        let pictures = pictures(&fs, &structured);
        let text = if answer.stdout.is_empty() { answer.stderr } else { answer.stdout };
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
