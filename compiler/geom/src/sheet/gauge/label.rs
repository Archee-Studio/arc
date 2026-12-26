#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Form {
    pub factor: f64,
    pub digits: u8,
    pub zeros: u8,
    pub comma: bool,
    pub step: f64,
    pub post: String,
    pub plain: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            factor: 1.0,
            digits: 2,
            zeros: 8,
            comma: true,
            step: 0.0,
            post: String::new(),
            plain: true,
        }
    }
}

const LEADING: u8 = 4;
const TRAILING: u8 = 8;
const HAIR: f64 = 1e-7;

impl Form {
    pub(super) fn scaled(&self, size: f64) -> f64 {
        let factor = self.factor.abs();
        if factor > 0.0 { size * factor } else { size }
    }

    #[must_use]
    pub fn number(&self, value: f64) -> String {
        let digits = self.digits.min(8);
        let value = if self.step > 0.0 {
            (value / self.step + 0.5 + HAIR).floor() * self.step
        } else {
            value
        };
        let grain = 10_f64.powi(i32::from(digits));
        let value = value.mul_add(grain, 0.5 + HAIR).floor() / grain;
        let mut text = format!("{value:.*}", usize::from(digits));
        if self.zeros & TRAILING != 0 && text.contains('.') {
            text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
        }
        if self.zeros & LEADING != 0 && text.starts_with("0.") {
            text.remove(0);
        }
        if self.comma {
            text = text.replace('.', ",");
        }
        text
    }

    fn sides(&self) -> (&str, &str) {
        self.post.split_once("<>").unwrap_or(("", &self.post))
    }

    fn whole(&self, number: &str) -> String {
        let (lead, tail) = self.sides();
        format!("{lead}{number}{tail}")
    }
}

const RING: &str = "%%c";
const RINGS: [&str; 4] = ["%%C", "Ø", "\u{2205}", "\u{2300}"];

#[must_use]
pub fn signed(kind: u8, post: &str) -> String {
    let (lead, tail) = post.split_once("<>").unwrap_or(("", post));
    if matches!(kind, super::ANGULAR | super::CORNER) {
        return if DEGREES.iter().any(|own| tail.starts_with(own)) {
            post.to_owned()
        } else {
            format!("{lead}<>{DEGREE}{tail}")
        };
    }
    let sign = match kind {
        super::DIAMETER => RING,
        super::RADIUS => "R",
        _ => "",
    };
    if lead.is_empty() && !sign.is_empty() {
        format!("{sign}<>{tail}")
    } else {
        post.to_owned()
    }
}

fn unled<'a>(text: &'a str, lead: &str) -> Option<&'a str> {
    let ring = || RINGS.iter().find_map(|own| text.strip_suffix(own));
    text.strip_suffix(lead)
        .or_else(|| if lead == RING { ring() } else { None })
}

fn once(form: &Form, text: &str) -> Form {
    let (lead, tail) = form.sides();
    let told = text.split_once("<>").is_some_and(|(head, _)| {
        !lead.is_empty() && !head.is_empty() && unled(head, lead).is_some()
    });
    Form {
        post: if told {
            format!("<>{tail}")
        } else {
            form.post.clone()
        },
        ..form.clone()
    }
}

const DEGREE: &str = "%%d";
const DEGREES: [&str; 3] = [DEGREE, "%%D", "\u{b0}"];

#[must_use]
pub fn plain_post(kind: u8, post: &str) -> String {
    let (lead, tail) = post.split_once("<>").unwrap_or(("", post));
    match (kind, DEGREES.iter().find_map(|own| tail.strip_prefix(own))) {
        (super::ANGULAR | super::CORNER, Some(tail)) => format!("{lead}<>{tail}"),
        _ => post.to_owned(),
    }
}

fn untailed<'a>(text: &'a str, tail: &str) -> Option<&'a str> {
    let round = || {
        let rest = tail.strip_prefix(DEGREE)?;
        DEGREES
            .iter()
            .find_map(|own| text.strip_prefix(own))?
            .strip_prefix(rest)
    };
    text.strip_prefix(tail).or_else(round)
}

const CODED: &str = "ACHQTWFfcp";

fn numbers(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut rest = text.char_indices().peekable();
    while let Some((at, letter)) = rest.next() {
        if letter == '\\' {
            if rest.next().is_some_and(|(_, code)| CODED.contains(code)) {
                rest.by_ref().find(|(_, own)| *own == ';');
            }
            continue;
        }
        if letter == '%' && rest.next_if(|(_, own)| *own == '%').is_some() {
            rest.next();
            continue;
        }
        let point = |own: char| matches!(own, '.' | ',');
        let starts = letter.is_ascii_digit()
            || (point(letter) && rest.peek().is_some_and(|(_, own)| own.is_ascii_digit()));
        if !starts {
            continue;
        }
        let mut end = at + letter.len_utf8();
        let mut pointed = point(letter);
        while let Some((next, own)) = rest.peek().copied() {
            let after = text.get(next + own.len_utf8()..).unwrap_or_default();
            let split = point(own) && !pointed && after.starts_with(|c: char| c.is_ascii_digit());
            if !own.is_ascii_digit() && !split {
                break;
            }
            pointed |= split;
            end = next + own.len_utf8();
            rest.next();
        }
        out.push((at, end));
    }
    out
}

fn found(text: &str, was: f64, skip: usize) -> Option<(usize, usize)> {
    let all = numbers(text);
    let miss = |&(from, to): &(usize, usize)| -> Option<f64> {
        let held = text.get(from..to)?.replace(',', ".");
        let digits = held.split_once('.').map_or(0, |(_, tail)| tail.len());
        let grain = 10_f64.powi(-i32::try_from(digits).ok()?);
        let value: f64 = held.parse().ok()?;
        let miss = (value - was).abs();
        (miss <= grain.mul_add(0.5, HAIR)).then_some(miss)
    };
    let told = all.get(skip).filter(|own| miss(own).is_some()).copied();
    let best = || {
        let mut found: Option<((usize, usize), f64)> = None;
        for own in &all {
            if let Some(off) = miss(own)
                && found.is_none_or(|(_, held)| off < held - HAIR)
            {
                found = Some((*own, off));
            }
        }
        found.map(|(own, _)| own)
    };
    told.or_else(best)
}

#[must_use]
pub fn renumber(text: &str, was: f64, now: &str, skip: usize) -> Option<String> {
    let (from, to) = found(text, was, skip)?;
    Some(format!("{}{now}{}", text.get(..from)?, text.get(to..)?))
}

fn reposted(text: &str, was: f64, skip: usize, (old, new): (&Form, &Form)) -> Option<String> {
    let (from, to) = found(text, was, skip)?;
    let (lead, tail) = old.sides();
    let head = unled(text.get(..from)?, lead)?;
    let rest = untailed(text.get(to..)?, tail)?;
    let number = text.get(from..to)?;
    Some(format!("{head}{}{rest}", new.whole(number)))
}

fn before(text: &str) -> usize {
    text.split_once("<>")
        .map_or(0, |(head, _)| numbers(head).len())
}

fn measured(text: &str) -> bool {
    text.is_empty() || text == "<>"
}

#[must_use]
pub fn relabel(
    label: &str,
    (was, text): (&str, &str),
    (old, new): (f64, f64),
    (before_form, form): (&Form, &Form),
) -> Option<String> {
    let (before_form, form) = (&once(before_form, was), &once(form, text));
    let lead = label
        .strip_prefix("\\A")
        .and_then(|rest| rest.split_once(';'))
        .map_or(0, |(head, _)| head.len() + 3);
    let (lead, own) = label.split_at(lead);
    let number = form.number(new);
    let skip = before(was) + before(&before_form.post);
    let shown = measured(was) || (was == text && was.contains("<>"));
    let changed;
    let own = if shown && before_form.post != form.post {
        changed = reposted(own, old, skip, (before_form, form))?;
        changed.as_str()
    } else {
        own
    };
    let skip = before(was) + before(&form.post);
    if was == text || (measured(was) && measured(text)) {
        if !measured(text) && !text.contains("<>") {
            return Some(label.to_owned());
        }
        if (old - new).abs() <= HAIR {
            return Some(format!("{lead}{own}"));
        }
        return renumber(own, old, &number, skip).map(|own| format!("{lead}{own}"));
    }
    if !measured(text) && !text.contains("<>") {
        return Some(format!("{lead}{text}"));
    }
    let value = if measured(was) {
        renumber(own, old, &number, skip)
    } else {
        form.plain.then(|| form.whole(&number))
    }?;
    Some(if measured(text) {
        format!("{lead}{value}")
    } else {
        format!("{lead}{}", text.replace("<>", &value))
    })
}

#[cfg(test)]
#[path = "label.test.rs"]
mod tests;
