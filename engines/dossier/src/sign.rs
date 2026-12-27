use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use arc_design::{Node, Value, share};
use arc_syntax::DIM_STEP;

use super::piece::Math;

const OWN: &str = include_str!("signs.txt");
pub(super) const GREEK: [&str; 24] = [
    "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "lambda", "mu", "nu",
    "xi", "rho", "sigma", "tau", "phi", "psi", "omega", "chi", "Delta", "Sigma", "Phi", "Omega",
    "pi",
];
const LETTERS: [char; 24] = [
    'α', 'β', 'γ', 'δ', 'ε', 'ζ', 'η', 'θ', 'λ', 'μ', 'ν', 'ξ', 'ρ', 'σ', 'τ', 'φ', 'ψ', 'ω', 'χ',
    'Δ', 'Σ', 'Φ', 'Ω', 'π',
];

pub(super) fn greek(name: &str) -> Option<char> {
    let at = GREEK.iter().position(|one| *one == name)?;
    LETTERS.get(at).copied()
}

static WORDS: LazyLock<BTreeMap<&str, &str>> = LazyLock::new(|| {
    let lines = OWN.lines().chain(share().signs.lines());
    let pairs = lines.filter_map(|line| line.split_once(" = "));
    pairs.collect()
});

pub(super) type Key = (String, String);

pub(super) const PRIME: char = '\u{2032}';

#[derive(Default)]
pub(super) struct Signs<'d> {
    known: HashMap<Key, Math>,
    held: BTreeMap<String, (String, &'d Value)>,
}

pub(super) fn stated(node: &Node, name: &str) -> Option<String> {
    let signs = node.fact("signs")?;
    signs.field(name)?.text().map(str::to_owned)
}

pub(super) fn signed(node: &Node) -> bool {
    matches!(node.fact("signs"), Some(Value::Record(_)))
}

fn letter(value: &Value) -> &'static str {
    let Some(number) = value.number() else {
        return "k";
    };
    let dims = number.dims.map(|one| f64::from(one) / f64::from(DIM_STEP));
    let [.., heat, angle] = dims;
    let turning = dims[..3].iter().all(|one| one.abs() < 0.1) || dims[0].abs() < 0.1;
    let dims = [
        dims[0],
        dims[1],
        dims[2],
        heat,
        if turning { angle } else { 0.0 },
    ];
    let [length, mass, time, heat, angle] = dims.map(|one| format!("{one:.0}"));
    let dims = [length, mass, time, heat, angle].join(" ");
    match dims.as_str() {
        "1 0 0 0 0" => "l",
        "2 0 0 0 0" => "A",
        "3 0 0 0 0" => "W",
        "0 1 0 0 0" => "G",
        "0 0 1 0 0" => "t",
        "1 1 -2 0 0" => "F",
        "2 1 -2 0 0" => "M",
        "-1 1 -2 0 0" => "sigma",
        "2 1 -3 0 0" => "P",
        "1 0 -1 0 0" => "v",
        "0 0 -1 0 1" | "0 0 -1 0 0" => "n",
        "0 0 0 0 1" => "alpha",
        "0 0 0 1 0" => "theta",
        _ => "k",
    }
}

fn tail(word: &str) -> Option<&'static str> {
    WORDS.get(format!("_{word}").as_str()).copied()
}

fn fits(sign: &str, value: &Value) -> bool {
    let main = sign.split('_').next().unwrap_or(sign);
    let wanted = match main {
        "sigma" | "tau" => "sigma",
        "T" | "M" => "M",
        "F" | "n" | "P" | "v" | "A" => main,
        "K" | "z" | "q" | "u" | "eta" | "Y" => "k",
        "a" | "b" | "d" | "l" | "h" | "D" | "r" | "m" => "l",
        _ => return true,
    };
    letter(value) == wanted
}

fn built(name: &str, value: &Value) -> String {
    let words = name.split('_').filter(|word| !word.is_empty());
    let (limits, words): (Vec<&str>, Vec<&str>) = words.partition(|word| *word == "limit");
    let known = |word: &str| WORDS.get(word).copied().filter(|sign| fits(sign, value));
    let sign = known(&words.join(" ")).map_or_else(
        || {
            let at = words.iter().rposition(|word| known(word).is_some());
            let base = at.and_then(|at| known(words.get(at)?));
            let (main, own) = base
                .unwrap_or_else(|| letter(value))
                .split_once('_')
                .unwrap_or((base.unwrap_or_else(|| letter(value)), ""));
            let rest = words
                .iter()
                .enumerate()
                .filter(|(index, _)| Some(*index) != at);
            let subs = rest.filter_map(|(_, word)| tail(word));
            let subs = std::iter::once(own)
                .chain(subs)
                .filter(|sub| !sub.is_empty());
            let subs: Vec<&str> = subs.collect();
            if subs.is_empty() {
                main.to_owned()
            } else {
                format!("{main}_{}", subs.join(","))
            }
        },
        str::to_owned,
    );
    if limits.is_empty() {
        sign
    } else {
        format!("[{sign}]")
    }
}

fn initials<'a>(words: impl Iterator<Item = &'a str>) -> String {
    let firsts = words.filter_map(|word| word.chars().next());
    firsts.filter(char::is_ascii_alphanumeric).collect()
}

fn own_words<'a>(name: &'a str, main: &str) -> Vec<&'a str> {
    let words = name.split(['_', '.']).filter(|word| !word.is_empty());
    let other = |word: &&str| {
        let sign = WORDS
            .get(word)
            .map(|sign| sign.split('_').next().unwrap_or(sign));
        *word != main && sign != Some(main)
    };
    words.filter(other).collect()
}

fn qualified(sign: &str, sub: &str) -> String {
    let (open, inner, close) = sign
        .strip_prefix('[')
        .and_then(|one| one.strip_suffix(']'))
        .map_or(("", sign, ""), |inner| ("[", inner, "]"));
    let link = if inner.contains('_') { "," } else { "_" };
    format!("{open}{inner}{link}{sub}{close}")
}

fn primed(sign: &str, count: usize) -> String {
    let at = sign
        .find('_')
        .unwrap_or_else(|| sign.trim_end_matches(']').len());
    let (main, rest) = sign.split_at(at);
    let marks: String = std::iter::repeat_n(PRIME, count).collect();
    format!("{main}{marks}{rest}")
}

fn subs(sign: &str) -> Vec<&str> {
    let inner = sign.trim_start_matches('[').trim_end_matches(']');
    let sub = inner.split_once('_').map_or("", |(_, sub)| sub);
    sub.split([',', '_'])
        .filter(|one| !one.is_empty())
        .collect()
}

fn candidates(sign: &str, node: &Node, name: &str) -> Vec<String> {
    let inner = sign.trim_start_matches('[');
    let main = inner.split(['_', ']']).next().unwrap_or(inner);
    let words = own_words(name, main);
    let part: Vec<&str> = node
        .name
        .split('_')
        .filter(|word| !word.is_empty())
        .collect();
    let home = part.iter().find_map(|word| tail(word)).map(str::to_owned);
    let field = initials(words.iter().copied());
    let whole = words.join("");
    let place = initials(part.iter().copied());
    let both = format!("{place}{field}");
    let own = subs(sign);
    let mut out = vec![sign.to_owned()];
    let quals = [home, Some(field), Some(place), Some(whole), Some(both)];
    for sub in quals.into_iter().flatten() {
        let one = qualified(sign, &sub);
        if !sub.is_empty() && !own.contains(&sub.as_str()) && !out.contains(&one) {
            out.push(one);
        }
    }
    out
}

pub(super) fn typeset(sign: &str) -> Math {
    if let Some(inner) = sign.strip_prefix('[').and_then(|one| one.strip_suffix(']')) {
        return Math::Wrap('[', Box::new(typeset(inner)), ']');
    }
    let (main, sub) = sign.split_once('_').unwrap_or((sign, ""));
    let subs = sub.split([',', '_']).filter(|one| !one.is_empty());
    let subs = subs.map(|one| one.replace('-', "\u{2212}"));
    Math::Sign(main.to_owned(), subs.collect())
}

impl<'d> Signs<'d> {
    pub(super) fn add(
        &mut self,
        key: Key,
        node: &Node,
        (name, value): (&str, &'d Value),
        used: &mut BTreeMap<String, String>,
    ) {
        if self.known.contains_key(&key) {
            return;
        }
        let given = stated(node, &key.1);
        let own = given.is_some();
        let sign = given.unwrap_or_else(|| built(name, value));
        let same = |one: &String| {
            self.held
                .get(one)
                .is_none_or(|(held, kept)| held == name && *kept == value)
                && (own || used.get(one).is_none_or(|held| held == name))
        };
        let twin = self
            .held
            .iter()
            .find(|(_, (held, kept))| held == name && *kept == value);
        let twin = twin.map(|(one, _)| one.clone());
        let listed = candidates(&sign, node, name);
        let found = twin.or_else(|| listed.iter().find(|one| same(one)).cloned());
        let sign = found.unwrap_or_else(|| {
            let more = (1_usize..).map(|count| primed(&sign, count));
            more.into_iter().find(|one| same(one)).unwrap_or_default()
        });
        used.entry(sign.clone()).or_insert_with(|| name.to_owned());
        self.held.insert(sign.clone(), (name.to_owned(), value));
        self.known.insert(key, typeset(&sign));
    }

    pub(super) fn get(&self, key: &Key) -> Option<&Math> {
        self.known.get(key)
    }
}
