use arc_design::Node;

const WORDS: &str = include_str!("vi.txt");
const KEPT: usize = 4;

#[derive(Clone, Copy, Debug)]
pub(super) struct Tongue {
    foreign: bool,
}

impl Tongue {
    pub(super) fn of(root: &Node) -> Self {
        let asked = crate::speech::language(root);
        let short = asked.and_then(|name| name.split('-').next());
        Self {
            foreign: short.is_some_and(|name| name.eq_ignore_ascii_case("vi")),
        }
    }

    pub(super) fn say(self, text: &str) -> String {
        let mut pairs = WORDS.lines().filter_map(|line| line.split_once(" = "));
        let found = pairs.find(|(known, _)| self.foreign && *known == text);
        found.map_or(text, |(_, said)| said).to_owned()
    }

    pub(super) fn fill(self, text: &str, value: &str) -> String {
        self.say(text).replacen("{}", value, 1)
    }

    pub(super) fn digits(self, value: f64) -> String {
        let whole = format!("{:.0}", value.abs()).len();
        let places = KEPT.saturating_sub(whole);
        let text = format!("{value:.places$}");
        let text = if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.')
        } else {
            &text
        };
        if self.foreign {
            text.replace('.', ",")
        } else {
            text.to_owned()
        }
    }
}
