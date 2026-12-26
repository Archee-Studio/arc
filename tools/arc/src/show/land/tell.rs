use arc_solid::{Box3, V3};
use arc_syntax::Lines as _;

use super::Kind;
use super::Landed;
use super::number;
use super::toward;
use crate::body::seat::sizes;

const FROM: [&str; 3] = ["left", "front", "bottom"];
const SHOWN: usize = 8;

fn listed(list: &[String]) -> String {
    match list {
        [most @ .., last] if !most.is_empty() => format!("{} and {last}", most.join(", ")),
        _ => list.concat(),
    }
}

fn spots(spots: &[[f64; 3]]) -> String {
    let each = spots.iter().take(SHOWN).map(|spot| {
        let each = spot.iter().zip(FROM);
        let each = each.map(|(at, side)| format!("{} from the {side}", number(*at)));
        each.collect::<Vec<_>>().join(", ")
    });
    let each: Vec<String> = each.collect();
    let more = if spots.len() > SHOWN { " ..." } else { "" };
    format!("starts {} of the part{more}", each.join("; "))
}

impl Landed {
    fn size(&self) -> Option<String> {
        let at = |[x, y, z]: [f64; 3]| V3::new(x, y, z);
        let (low, high) = (at(self.low?), at(self.high?));
        (self.copies == 1).then(|| sizes(&Box3 { low, high }))
    }

    fn hole(&self, meets: &str) -> String {
        let d = self.d.map_or_else(String::new, number);
        let deep = if self.meets.is_empty() {
            "touches no material".to_owned()
        } else if self.through {
            format!("through {meets}, {} thick", number(self.thick))
        } else {
            format!(
                "blind in {meets}, {} deep of {}",
                number(self.depth),
                number(self.thick)
            )
        };
        format!("hole d {d} {}, {deep}", toward(self.way))
    }

    fn edge(&self) -> Option<String> {
        let edges = self.edges.iter();
        let edges = edges.map(|edge| format!("{} {}", edge.side, number(edge.away)));
        let edges: Vec<String> = edges.collect();
        (!edges.is_empty()).then(|| format!("nearest edge {}", edges.join(", ")))
    }

    fn line(&self) -> String {
        let times = if self.copies > 1 {
            format!("{}x ", self.copies)
        } else {
            String::new()
        };
        let meets = if self.meets.is_empty() {
            "nothing".to_owned()
        } else {
            self.meets.join(" and ")
        };
        let mut out = Vec::new();
        match self.kind {
            Kind::Solid if self.host.is_empty() => out.push("stands first".to_owned()),
            Kind::Solid if self.touches.is_empty() && self.clear.is_empty() => {
                out.push("touches nothing".to_owned());
            }
            Kind::Solid if self.touches.is_empty() => {}
            Kind::Solid => out.push(format!("touches {}", listed(&self.touches))),
            Kind::Cut => out.push(format!("cut in {meets}")),
            Kind::Hole => out.push(self.hole(&meets)),
        }
        out.extend(self.clear.iter().cloned());
        if let Some(first) = out.first_mut() {
            first.insert_str(0, &times);
        }
        if self.kind != Kind::Hole {
            let seen = self.seen.as_ref();
            let seen = seen.map_or_else(String::new, |side| format!(", seen from the {side}"));
            out.extend(self.size().map(|size| format!("{size}{seen}")));
        }
        match &self.join {
            Some(join) => out.push(format!("`{join}`")),
            None if !self.place.is_empty() => out.push(self.place.clone()),
            None if self.kind == Kind::Hole => out.push(spots(&self.spots)),
            None => {}
        }
        out.extend(self.off.clone());
        out.extend(self.edge());
        format!("{}: {}", self.landed, out.join("; "))
    }
}

pub(crate) fn show(found: &[Landed], out: &mut String) {
    if found.is_empty() {
        return;
    }
    out.line(format_args!(
        "where things landed, in mm; a line in `` is the join that puts it there"
    ));
    for one in found {
        out.line(format_args!("  {}", one.line()));
    }
}
