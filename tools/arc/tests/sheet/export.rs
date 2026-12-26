use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Default)]
struct Seen {
    heads: Vec<String>,
    shown: usize,
    inline: usize,
    text: String,
}

fn render(form: &str) -> PathBuf {
    let place = crate::place::own(module_path!()).join("export");
    fs::create_dir_all(&place).unwrap();
    let design = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parts/gearbox.arcl");
    let out = place.join(format!("gearbox.{form}"));
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["render", design.to_str().unwrap(), "--dossier", form, "-o"])
        .arg(&out)
        .output()
        .unwrap();
    let said = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    assert!(done.status.success(), "{said}");
    out
}

fn literals(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut letters = line.chars();
    while let Some(letter) = letters.next() {
        if letter != '"' {
            continue;
        }
        let mut one = String::new();
        while let Some(letter) = letters.next() {
            match letter {
                '"' => break,
                '\\' => match letters.next() {
                    Some('n') => one.push('\n'),
                    Some(other) => one.push(other),
                    None => {}
                },
                other => one.push(other),
            }
        }
        out.push(one);
    }
    out
}

fn typ() -> (Seen, Vec<String>) {
    let text = fs::read_to_string(render("typ")).unwrap();
    let body = text.split("\n#show: dossier\n").nth(1).unwrap();
    let mut seen = Seen::default();
    let mut values = Vec::new();
    for line in body.lines() {
        let said = literals(line);
        if line.starts_with("#part(") || line.starts_with("#section(") {
            seen.heads.push(said.join(" "));
        } else if line.starts_with("#chapter(") {
            seen.heads.push(format!("Chapter {}. {}", said[0], said[1]));
        }
        if !line.starts_with("#picture(") {
            let numbers = said
                .into_iter()
                .filter(|one| one.contains(|c: char| c.is_ascii_digit()));
            values.extend(numbers);
        }
    }
    seen.shown = body.matches("formula: $").count();
    let marks = body.matches('$').count() / 2;
    seen.inline = marks - seen.shown - body.matches("sign: $").count();
    (seen, values)
}

fn unescape(text: &str) -> String {
    let mut text = text.to_owned();
    for (at, mark) in "\u{2070}\u{b9}\u{b2}\u{b3}\u{2074}\u{2075}\u{2076}\u{2077}\u{2078}\u{2079}"
        .chars()
        .enumerate()
    {
        text = text.replace(&format!("\\textsuperscript{{{at}}}"), &mark.to_string());
    }
    let pairs = [
        ("\\textsuperscript{\\textminus}", "\u{207b}"),
        ("\\textbackslash{}", "\\"),
        ("\\textasciicircum{}", "^"),
        ("\\textasciitilde{}", "~"),
        ("\\\\\n", "\n"),
        ("\\{", "{"),
        ("\\}", "}"),
        ("\\$", "$"),
        ("\\&", "&"),
        ("\\#", "#"),
        ("\\_", "_"),
        ("\\%", "%"),
        ("\\textsuperscript{+}", "\u{207a}"),
    ];
    for (from, to) in pairs {
        text = text.replace(from, to);
    }
    text
}

fn braced(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut one = String::new();
    let mut last = ' ';
    for letter in text.chars() {
        match letter {
            '{' if last != '\\' => {
                if depth > 0 {
                    one.push(letter);
                }
                depth += 1;
            }
            '}' if last != '\\' => {
                depth -= 1;
                if depth == 0 {
                    out.push(unescape(&std::mem::take(&mut one)));
                } else {
                    one.push(letter);
                }
            }
            _ if depth > 0 => one.push(letter),
            _ => {}
        }
        last = letter;
    }
    out
}

fn tex() -> Seen {
    let text = fs::read_to_string(render("tex")).unwrap();
    let mut seen = Seen::default();
    for line in text.lines() {
        if line.starts_with("\\dossierpart{") || line.starts_with("\\dossiersection{") {
            seen.heads.push(braced(line).join(" "));
        } else if line.starts_with("\\dossierchapter{") {
            let said = braced(line);
            seen.heads.push(format!("Chapter {}. {}", said[0], said[1]));
        }
    }
    seen.shown = text.matches("\\begin{equation*}").count();
    seen.inline = text.matches("\\(").count();
    seen.text = unescape(&text);
    seen
}

fn xml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

fn words(xml_text: &str) -> String {
    let mut out = String::new();
    for tag in ["<w:t", "<m:t"] {
        for piece in xml_text.split(tag).skip(1) {
            let Some((head, rest)) = piece.split_once('>') else {
                continue;
            };
            if head.ends_with('/') || !(head.is_empty() || head.starts_with(' ')) {
                continue;
            }
            let end = if tag == "<w:t" { "</w:t>" } else { "</m:t>" };
            out.push_str(&xml(rest.split(end).next().unwrap()));
        }
    }
    out
}

fn docx() -> Seen {
    let file = fs::File::open(render("docx")).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    let mut text = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    let mut seen = Seen::default();
    for para in text.split("<w:p>").skip(1) {
        let para = para.split("</w:p>").next().unwrap();
        if para.contains("w:pStyle w:val=\"Heading1\"")
            || para.contains("w:pStyle w:val=\"Heading2\"")
        {
            seen.heads.push(words(para));
        }
    }
    seen.shown = text.matches("<m:oMathPara>").count();
    seen.inline = text.matches("<m:oMath>").count() - seen.shown;
    seen.text = words(&text);
    seen
}

#[test]
fn typst_latex_and_word_hold_the_same_heads_values_and_formulas() {
    let (typ, values) = typ();
    let (tex, docx) = (tex(), docx());
    assert!(typ.heads.len() >= 10, "{:?}", typ.heads);
    assert!(typ.shown >= 10 && typ.inline >= 20, "{typ:?}");
    assert!(values.len() >= 100, "{values:?}");
    assert_eq!(tex.heads, typ.heads);
    assert_eq!(docx.heads, typ.heads);
    assert_eq!((tex.shown, tex.inline), (typ.shown, typ.inline));
    assert_eq!((docx.shown, docx.inline), (typ.shown, typ.inline));
    let flat = docx.text.replace('\n', "");
    for value in &values {
        let joined = value.replace('\u{2060}', "");
        assert!(tex.text.contains(&joined), "tex lacks {value:?}");
        assert!(
            flat.contains(&value.replace('\n', "")),
            "docx lacks {value:?}"
        );
    }
}
