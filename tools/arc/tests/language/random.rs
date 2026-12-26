use arc::{Source, format, parse};
use arc_design::{Library, design, survey};

const PIECES: [&str; 47] = [
    "arc 0.1.0\n",
    "part ",
    "p",
    "q ",
    "in ",
    "let ",
    "join ",
    "check ",
    "use ",
    "rule ",
    "for ",
    "where ",
    "say ",
    "change ",
    "set ",
    "{",
    "}",
    "[",
    "]",
    "(",
    ")",
    "=",
    ",",
    ".",
    ":",
    "-",
    "+",
    "* ",
    "/ ",
    "^",
    "<=",
    "==",
    "and ",
    "not ",
    "\n",
    "\n",
    "\"",
    "20 mm",
    "3 ",
    "1e9 deg",
    "d ",
    "block ",
    "cylinder ",
    "assumed ",
    "//",
    "é",
    "\u{0}",
];

struct Dice(u64);

impl Dice {
    fn roll(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(most.max(1)).unwrap()).unwrap()
    }
}

fn survives(text: &str) {
    let source = Source::new("p.arcl", text);
    drop(parse(&source));
    let once = format(&source);
    let twice = format(&Source::new("p.arcl", once.as_str()));
    assert_eq!(once, twice, "{text:?}");
    let reader = |path: &str| (path == "p.arcl").then(|| text.to_owned());
    if let Ok(library) = Library::load("p.arcl", &reader) {
        drop(design(&library, None));
        drop(survey(&library));
    }
}

#[test]
fn any_text_is_read_without_a_crash() {
    let mut dice = Dice(0x2545_F491_4F6C_DD1D);
    for _ in 0..4000 {
        let count = dice.roll(60);
        let text: String = (0..count)
            .filter_map(|_| PIECES.get(dice.roll(PIECES.len())))
            .copied()
            .collect();
        survives(&text);
        survives(&format!("arc 0.1.0\npart p {{\n{text}"));
    }
}

#[test]
fn a_broken_copy_of_a_good_file_is_read_without_a_crash() {
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    for good in [
        include_str!("../parts/bracket.arcl"),
        include_str!("../parts/collar.arcl"),
        include_str!("../parts/arm.arcl"),
    ] {
        for _ in 0..150 {
            let mut letters: Vec<char> = good.chars().collect();
            let from = dice.roll(letters.len());
            let to = (from + dice.roll(12)).min(letters.len());
            let piece = PIECES[dice.roll(PIECES.len())].chars();
            letters.splice(from..to, piece);
            survives(&letters.into_iter().collect::<String>());
        }
    }
}

#[test]
fn deep_text_gets_a_message() {
    let stack = if cfg!(debug_assertions) { 8 } else { 2 } << 20;
    let thread = std::thread::Builder::new().stack_size(stack);
    thread.spawn(deep).unwrap().join().unwrap();
}

fn deep() {
    let long = |count: usize| {
        let rows = (0..count).map(|at| format!("  a{at} = a{} + 1\n", at + 1));
        format!("{}  a{count} = 1\n", rows.collect::<String>())
    };
    let parts = |count: usize| {
        let rows = (0..count).map(|at| format!("part p{} {{\n  a = p{at} {{}}\n}}\n", at + 1));
        format!(
            "  a = 1\n}}\n{}part last {{\n  a = p{count} {{}}\n",
            rows.collect::<String>()
        )
    };
    let many = 5000;
    for (body, message) in [
        (
            format!("a = {}1{}\n", "(".repeat(many), ")".repeat(many)),
            "nested",
        ),
        (
            format!("a = {}1{}\n", "[".repeat(many), "]".repeat(many)),
            "nested",
        ),
        (
            format!("a = {}1{}\n", "{ a = ".repeat(many), " }".repeat(many)),
            "nested",
        ),
        (format!("a = {}1\n", "- ".repeat(many)), "nested"),
        (format!("a = {}1\n", "1 ^ ".repeat(many)), "nested"),
        (format!("a = {}1\n", "1 + ".repeat(many)), "steps"),
        (long(many), "too long a row"),
        (parts(200), "parts inside parts"),
    ] {
        let text = format!("arc 0.1.0\npart p0 {{\n{body}}}\n");
        let reader = |path: &str| (path == "p.arcl").then(|| text.clone());
        let reports = match Library::load("p.arcl", &reader) {
            Ok(library) => design(&library, None).err().unwrap(),
            Err(reports) => reports,
        };
        let found = reports
            .iter()
            .any(|report| report.message.contains(message));
        let first = reports.first().map(|report| report.message.as_str());
        assert!(found, "{message}: {first:?}");
    }
    let sum = format!("arc 0.1.0\npart p {{\n  a = {}1\n}}\n", "1 + ".repeat(900));
    survives(&sum);
}
