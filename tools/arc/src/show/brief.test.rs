use proptest::prelude::*;

use super::*;

fn note(n: usize) -> String {
    format!(
        "note: design/box.arcl:{n} box.lid.hole{n}: a dim line runs through the text `⌀{n}`\n    move the size off the text\n"
    )
}

#[test]
fn a_short_answer_stays_whole() {
    let text = note(1);
    let short = brief(text.clone(), "verify");
    assert_eq!(short.text, text);
    assert!(short.told.is_none());
}

#[test]
fn notes_alike_are_counted_and_all_of_them_are_kept_in_a_file() {
    let mut whole = String::from("outputs/box.dxf  A3 at scale 1\n");
    for n in 0..200 {
        whole.push_str(&note(n));
    }
    whole.push_str("next: arc verify design/box.arcl\n");
    let short = brief(whole.clone(), "render");
    assert!(short.text.len() <= BUDGET, "{}", short.text.len());
    assert_eq!(short.text.matches("a dim line runs through").count(), ALIKE);
    assert!(short.text.contains("... and 197 more like the one above"));
    assert!(short.text.ends_with("next: arc verify design/box.arcl\n"));
    let told = short.told.unwrap_or_default();
    assert!(
        told.contains(&format!("of {} bytes", whole.len())),
        "{told}"
    );
    assert!(
        told.contains("394 lines like the ones shown are counted"),
        "{told}"
    );
    let path = told
        .split("all of it is in ")
        .nth(1)
        .and_then(|rest| rest.split(": ").next())
        .unwrap_or_default();
    assert_eq!(
        std::fs::read_to_string(path).ok().as_deref(),
        Some(whole.as_str())
    );
}

#[test]
fn many_different_lines_keep_the_head_and_the_tail_and_say_how_many_are_left_out() {
    let whole: String = (0..400)
        .map(|n| {
            format!("{} holds\n", "word ".repeat(n % 7 + 1))
                .replace("word", &format!("w{}", "x".repeat(n % 13)))
        })
        .collect();
    let short = brief(whole.clone(), "read");
    assert!(short.text.len() <= BUDGET);
    assert!(short.text.contains("lines left out here"));
    assert!(
        short
            .told
            .is_some_and(|told| told.contains(&format!("of {} bytes", whole.len())))
    );
}

#[test]
fn a_long_line_is_clipped_with_its_size() {
    let whole = format!("{}\n", "é".repeat(5_000));
    let short = brief(whole, "read");
    assert!(short.text.contains("...(+"));
    assert!(short.text.len() < LINE + 64);
}

#[test]
fn brief_in_spills_into_workspace_scratch_arc_not_temp_dir() {
    use std::time::{SystemTime, UNIX_EPOCH};

    let mut whole = String::from("verify header\n");
    for n in 0..200 {
        whole.push_str(&note(n));
    }
    let tmp_arc = std::env::temp_dir().join("arc").display().to_string();
    for marker in ["scratch", "design"] {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root =
            std::env::temp_dir().join(format!("arc_brief_{marker}_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(root.join(marker)).expect("mkdir marker");
        let short = brief_in(whole.clone(), "verify", &root, None);
        let told = short.told.expect("told");
        let path = kept_at(&told);
        assert!(path.starts_with("scratch/arc/verify-"), "{marker}: {path}");
        assert!(path.ends_with(".txt"), "{marker}: {path}");
        assert!(!path.starts_with(&tmp_arc), "{marker}: {path}");
        assert!(!path.starts_with("/tmp/arc/"), "{marker}: {path}");
        let saved = std::fs::read_to_string(root.join(&path)).expect("read spilled");
        assert_eq!(saved, whole);
        let _rm = std::fs::remove_dir_all(&root);
    }
}

fn told_count(told: &str, before: &str) -> usize {
    told.split(before)
        .next()
        .and_then(|head| head.rsplit(' ').next())
        .and_then(|number| number.parse().ok())
        .unwrap_or(usize::MAX)
}

fn kept_at(told: &str) -> String {
    let path = told.split("all of it is in ").nth(1).unwrap_or_default();
    path.split(": ").next().unwrap_or_default().to_owned()
}

fn marker(line: &str) -> bool {
    line.ends_with(" more like the one above") || line.contains(" lines left out here")
}

fn tag(n: usize) -> String {
    let mut out = String::from("q");
    let mut left = n;
    loop {
        out.push(char::from(b'a' + u8::try_from(left % 26).unwrap_or(0)));
        left /= 26;
        if left == 0 {
            return out;
        }
    }
}

fn plain() -> impl Strategy<Value = String> {
    prop::collection::vec(("[a-z]{1,12}", 0..60_usize), 1..400).prop_map(|rows| {
        let each = rows
            .iter()
            .enumerate()
            .map(|(n, (word, long))| format!("{} {word} {}\n", tag(n), "w".repeat(*long * 8)));
        each.collect()
    })
}

fn mixed() -> impl Strategy<Value = String> {
    let line = (
        0..3_usize,
        prop::collection::vec("[a-z0-9]{1,9}", 0..8),
        0..20_usize,
    );
    prop::collection::vec(line, 1..600).prop_map(|rows| {
        let each = rows.iter().map(|(pad, words, long)| {
            let tail = if *long == 0 {
                "x".repeat(500)
            } else {
                String::new()
            };
            format!("{}{}{tail}\n", "  ".repeat(*pad), words.join(" "))
        });
        each.collect()
    })
}

proptest! {
    #[test]
    fn an_answer_at_or_under_the_limit_is_untouched(whole in "(?s).{0,1400}") {
        prop_assume!(whole.len() <= BUDGET);
        let short = brief(whole.clone(), "read");
        prop_assert_eq!(&short.text, &whole);
        prop_assert!(short.told.is_none());
        let edge = format!("{whole}{}", "x".repeat(BUDGET - whole.len()));
        let short = brief(edge.clone(), "read");
        prop_assert_eq!(short.text, edge);
        prop_assert!(short.told.is_none());
    }

    #[test]
    fn the_head_the_tail_and_the_file_give_back_the_whole_answer(whole in plain()) {
        prop_assume!(whole.len() > BUDGET);
        let short = brief(whole.clone(), "search");
        let told = short.told.unwrap_or_default();
        prop_assert!(short.text.len() <= BUDGET, "{}", short.text.len());
        prop_assert_eq!(std::fs::read_to_string(kept_at(&told)).ok(), Some(whole.clone()));
        prop_assert!(told.contains(&format!("of {} bytes", whole.len())), "{}", told);
        let lines: Vec<&str> = whole.lines().collect();
        let shown: Vec<&str> = short.text.lines().collect();
        let cut = shown.iter().position(|line| line.contains(" lines left out here"));
        let (head, tail) = match cut {
            Some(at) => (&shown[..at], &shown[at + 1..]),
            None => (&shown[..], &shown[..0]),
        };
        let left = cut.map_or(0, |at| told_count(shown[at], " lines left out here"));
        prop_assert_eq!(head.len() + left + tail.len(), lines.len());
        let clipped: Vec<String> = lines.iter().map(|line| clip(line)).collect();
        prop_assert!(head.iter().zip(&clipped).all(|(a, b)| a == b));
        let from = lines.len() - tail.len();
        prop_assert!(tail.iter().zip(&clipped[from..]).all(|(a, b)| a == b));
        prop_assert_eq!(told_count(&told, &format!(" of {} lines", lines.len())), head.len() + tail.len());
    }

    #[test]
    fn a_folded_answer_shows_only_its_own_lines_and_counts_the_rest(whole in mixed()) {
        prop_assume!(whole.len() > BUDGET);
        let short = brief(whole.clone(), "verify");
        let told = short.told.unwrap_or_default();
        prop_assert!(short.text.len() <= BUDGET, "{}", short.text.len());
        prop_assert_eq!(std::fs::read_to_string(kept_at(&told)).ok(), Some(whole.clone()));
        let clipped: Vec<String> = whole.lines().map(clip).collect();
        let mut rest = clipped.iter();
        for line in short.text.lines().filter(|line| !marker(line)) {
            prop_assert!(rest.any(|one| one == line), "{} is no line of the answer", line);
        }
        let (lines, folded) = fold(&whole);
        let markers = lines.iter().filter(|line| marker(line)).count();
        prop_assert_eq!(lines.len() - markers + folded, clipped.len());
        let left = short
            .text
            .lines()
            .find(|line| line.contains(" lines left out here"))
            .map_or(0, |line| told_count(line, " lines left out here"));
        let shown = told_count(&told, &format!(" of {} lines", clipped.len()));
        prop_assert_eq!(shown + left, lines.len());
    }
}
