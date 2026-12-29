const TABLE: &str = include_str!("iso286.txt");

fn row(name: &str) -> impl Iterator<Item = f64> {
    TABLE
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter(move |(known, _)| *known == name)
        .flat_map(|(_, values)| values.split(' '))
        .filter_map(|value| value.parse().ok())
}

fn look(name: &str, size: f64) -> Option<f64> {
    let count = row(name).count();
    let ranges = if count == row("size").count() {
        "size"
    } else {
        "fine"
    };
    row(ranges)
        .zip(row(name))
        .find(|(upto, _)| size <= *upto)
        .map(|(_, value)| value)
}

#[must_use]
fn it_width_um(nominal_mm: f64, grade: u32) -> Option<f64> {
    if !nominal_mm.is_finite() || nominal_mm <= 0.0 {
        return None;
    }
    look(&format!("IT{grade}"), nominal_mm)
}

#[must_use]
pub fn limits_um(nominal_mm: f64, class: &str) -> Option<(f64, f64)> {
    let at = class.find(|c: char| c.is_ascii_digit())?;
    let (letters, number) = class.split_at_checked(at)?;
    let number: u32 = number.parse().ok()?;
    let wide = it_width_um(nominal_mm, number)?;
    let low = letters.to_ascii_lowercase();
    let hole = letters != low;
    if low == "js" {
        return Some((wide / 2.0, -wide / 2.0));
    }
    let mut base = look(&low, nominal_mm)?;
    let early = matches!(low.as_str(), "c" | "d" | "e" | "f" | "g" | "h");
    match (early, hole) {
        (true, true) => return Some((base + wide, base)),
        (true, false) => return Some((-base, -base - wide)),
        _ => {}
    }
    if !hole {
        if low == "k" && !(4..=7).contains(&number) {
            base = 0.0;
        }
        return Some((base + wide, base));
    }
    let soft = matches!(low.as_str(), "k" | "m" | "n");
    let last = if soft { 8 } else { 7 };
    let lift = if nominal_mm > 3.0 && number <= last {
        wide - it_width_um(nominal_mm, number - 1)?
    } else {
        0.0
    };
    let upper = match low.as_str() {
        "k" if number > 8 => return None,
        "n" if number > 8 && nominal_mm > 3.0 => 0.0,
        "m" if number == 6 && nominal_mm > 250.0 && nominal_mm <= 315.0 => -9.0,
        _ => lift - base,
    };
    Some((upper, upper - wide))
}

const LETTERS: [&str; 14] =
    ["c", "d", "e", "f", "g", "h", "js", "k", "m", "n", "p", "r", "s", "u"];

#[must_use]
pub fn is_class(class: &str) -> bool {
    limits_um(10.0, class).is_some()
}

#[must_use]
pub fn classes() -> String {
    format!("{}, with grades 3 to 14, small for a shaft and capital for a hole", LETTERS.join(" "))
}
