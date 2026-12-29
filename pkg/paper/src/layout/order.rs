use crate::lower::{CAD_HINTS, Node, Value, cad_hint_spec, deprecation_message};
use arc_solid::{Body, Leaf, Shape};

pub(crate) use crate::ink::norm::Number;
use crate::layout::sheet::Note;
use crate::layout::marks::Plate;
pub(crate) use crate::project::part::ring::{Form, Stand};
pub(crate) use crate::layout::table::block::{Count, Row};
pub(crate) use crate::project::view::camera::VIEWS;
pub(crate) use crate::project::view::open::Side;

pub(crate) struct Order<'d> {
    pub(crate) root: &'d Node,
    pub(crate) plate: Option<Plate>,
    pub(crate) notes: Vec<Note>,
    pub(crate) told: Vec<crate::layout::check::Told>,
    pub(crate) owed: Vec<crate::layout::sheet::Gap>,
    pub(crate) more: Option<String>,
}

impl<'d> Order<'d> {
    pub(crate) fn hint(&self, name: &str) -> Option<&'d Value> {
        crate::layout::rules::wrap::sheet_hint(self.root, name)
    }

    pub(crate) fn length(&self, name: &str) -> Option<f64> {
        self.hint(name).and_then(Value::number).map(|q| q.base)
    }

    pub(crate) fn flag(&self, name: &str) -> Option<bool> {
        self.hint(name).and_then(Value::flag)
    }

    pub(crate) fn hidden(&self) -> Option<bool> {
        let none = self.hint("hidden").and_then(Value::text) == Some("none");
        self.flag("hidden").or(none.then_some(false))
    }

    pub(crate) fn told<T>(&mut self, found: Result<T, String>) -> Option<T> {
        found.map_err(|message| self.notes.push(Note(message))).ok()
    }

    pub(crate) fn third(&mut self) -> bool {
        match self.hint("projection").and_then(Value::text) {
            Some("third") => true,
            Some("first") | None => false,
            Some(other) => {
                self.notes.push(Note(format!(
                    "there is no projection `{other}`; use first or third"
                )));
                false
            }
        }
    }

    pub(crate) fn form(&mut self, rule: Number) -> Form {
        let given = self.hint("numbers");
        let given = given.map(|own| own.field("form").unwrap_or(own));
        let stand = match given.and_then(Value::text) {
            None | Some("shelf") => Stand::Shelf,
            Some("circle") => Stand::Circle,
            Some(other) => {
                self.notes.push(Note(format!(
                    "part numbers stand on a `shelf` or in a `circle`, not `{other}`"
                )));
                Stand::Shelf
            }
        };
        Form::new(stand, rule)
    }

    pub(crate) fn count(&mut self, rows: &[Row<'_>]) -> Count {
        let mut out = Count {
            all: rows.len(),
            from: 1,
            listed: false,
            last: Vec::new(),
        };
        let Some(Value::Record(fields)) = self.hint("numbers") else {
            return out;
        };
        for (name, value) in fields {
            let wrong = match (name.as_str(), value) {
                ("form", _) => None,
                ("order", Value::Text(way)) if way == "around" || way == "list" => {
                    out.listed = way == "list";
                    None
                }
                ("order", _) => Some("numbers go `around` each view or down the `list`".to_owned()),
                ("from", _) => match value.number().and_then(|own| whole(own.base)) {
                    Some(from) => {
                        out.from = from;
                        None
                    }
                    None => Some("`from` is the first number, 1 to 999".to_owned()),
                },
                ("last", Value::Text(_) | Value::List(_)) => {
                    let names: Vec<&str> = match value {
                        Value::List(items) => items.iter().filter_map(Value::text).collect(),
                        _ => value.text().into_iter().collect(),
                    };
                    let mut lost = Vec::new();
                    for name in names {
                        match rows.iter().position(|row| row.called(name)) {
                            Some(at) if !out.last.contains(&at) => out.last.push(at),
                            Some(_) => {}
                            None => lost.push(format!("`{name}`")),
                        }
                    }
                    (!lost.is_empty())
                        .then(|| format!("no part in the list is called {}", lost.join(" or ")))
                }
                _ => Some(format!(
                    "`cad.numbers` has no `{name}`; it takes form, order, from and last"
                )),
            };
            self.notes.extend(wrong.map(Note));
        }
        out
    }

    pub(crate) fn side(&mut self) -> Side {
        let turned = self.length("turn").unwrap_or(0.0).sin() < -0.5;
        let usual = if turned { Side::Upper } else { Side::Lower };
        let given = self.hint("half").map(|value| value.text().unwrap_or(""));
        match given {
            None => usual,
            Some("lower") => Side::Lower,
            Some("upper") => Side::Upper,
            Some(_) => {
                let text = "cad.half is the side of the axis that is cut: \"upper\" or \"lower\"";
                self.notes.push(Note(text.to_owned()));
                usual
            }
        }
    }

    pub(crate) fn texts(&self, name: &str) -> Option<Vec<&'d str>> {
        match self.hint(name)? {
            Value::Text(text) => Some(vec![text]),
            Value::List(items) => Some(items.iter().filter_map(Value::text).collect()),
            _ => None,
        }
    }

    pub(crate) fn unknown(&mut self) {
        for node in self.root.walk() {
            let Some(Value::Record(fields)) = node.fact("cad") else {
                continue;
            };
            for (name, _) in fields {
                match cad_hint_spec(name) {
                    Some(_) => {
                        if let Some(message) = deprecation_message(name)
                            && !self.notes.iter().any(|note| note.0 == message)
                        {
                            self.notes.push(Note(message));
                        }
                    }
                    None if name == "bom" => {
                        let path = &node.path;
                        self.notes.push(Note(format!(
                            "`{path}.cad.bom` was ignored; the BOM is generated automatically from assembly parts and names — use `cad.tables` for custom tables"
                        )));
                    }
                    None => {
                        let path = &node.path;
                        let suggestion = closest_hints(name);
                        let hint = if suggestion.is_empty() {
                            "run `arc --skill sheet` for valid keys".to_owned()
                        } else {
                            format!("did you mean {}?", suggestion.join(", "))
                        };
                        self.notes
                            .push(Note(format!("`{path}.cad.{name}` was ignored; {hint}")));
                    }
                }
            }
        }
    }

    pub(crate) fn views(&mut self, bodies: &[Body]) -> (Vec<String>, Vec<f64>) {
        let mut sections: Vec<f64> = match self.hint("sections") {
            Some(Value::List(items)) => items
                .iter()
                .filter_map(Value::number)
                .map(|q| q.base)
                .collect(),
            Some(Value::Number(at)) => vec![at.base],
            _ => Vec::new(),
        };
        if let Some(names) = self.texts("views") {
            let none = names.is_empty();
            let mut kept = Vec::new();
            for name in names {
                if VIEWS.contains(&name) {
                    kept.push(name.to_owned());
                } else {
                    let known = VIEWS.join(", ");
                    self.notes
                        .push(Note(format!("there is no view `{name}`; use {known}")));
                }
            }
            if let ([front], [body]) = (kept.as_slice(), bodies)
                && front == "front"
                && self.hint("sections").is_none()
                && self.flag("auto") != Some(false)
            {
                sections = slots(body);
            }
            if none || !kept.is_empty() {
                return (kept, sections);
            }
        }
        let picture = self.flag("picture") == Some(true);
        let named = |names: &[&str]| {
            let more = picture.then_some("iso");
            let all = names.iter().copied().chain(more);
            all.map(str::to_owned).collect()
        };
        if let Some(plate) = &self.plate {
            return (named(&plate.names()), sections);
        }
        let [body] = bodies else {
            return (named(&["front", "top", "left"]), sections);
        };
        if !body.leaves.iter().filter(|leaf| !leaf.cut).all(coaxial) {
            return (named(&["front", "top", "left"]), sections);
        }
        let hollow = body
            .leaves
            .iter()
            .any(|leaf| coaxial(leaf) && (leaf.cut || leaf.shape.outline().bounds().0.1 > 1e-6));
        let others: Vec<f64> = body
            .leaves
            .iter()
            .filter(|leaf| leaf.cut && !coaxial(leaf))
            .map(|leaf| leaf.bounds.middle().x)
            .collect();
        if hollow {
            let side: &[&str] = if others.is_empty() {
                &["section"]
            } else {
                &["section", "left"]
            };
            return (named(side), sections);
        }
        if self.hint("sections").is_none() {
            sections = apart(others);
        }
        (named(&["front"]), sections)
    }
}

fn edit_dist(a: &str, b: &str) -> usize {
    let mut prev: Vec<usize> = (0..=b.chars().count()).collect();
    let mut curr = vec![0_usize; prev.len()];
    for (i, ca) in a.chars().enumerate() {
        if let Some(first) = curr.first_mut() {
            *first = i + 1;
        }
        for (j, cb) in b.chars().enumerate() {
            let cost = usize::from(ca != cb);
            let del = prev.get(j + 1).copied().unwrap_or(0) + 1;
            let ins = curr.get(j).copied().unwrap_or(0) + 1;
            let sub = prev.get(j).copied().unwrap_or(0) + cost;
            if let Some(slot) = curr.get_mut(j + 1) {
                *slot = del.min(ins).min(sub);
            }
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev.last().copied().unwrap_or(usize::MAX)
}

fn closest_hints(name: &str) -> Vec<&'static str> {
    let limit = (name.chars().count() / 2).clamp(2, 3);
    let mut ranked: Vec<(usize, &'static str)> = CAD_HINTS
        .iter()
        .map(|spec| (edit_dist(name, spec.name), spec.name))
        .filter(|(dist, _)| *dist <= limit)
        .collect();
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    ranked.truncate(3);
    ranked.into_iter().map(|(_, hint)| hint).collect()
}

fn whole(value: f64) -> Option<usize> {
    (1..1000_u16)
        .find(|own| (f64::from(*own) - value).abs() < 1e-9)
        .map(usize::from)
}

fn coaxial(leaf: &Leaf) -> bool {
    matches!(leaf.shape, Shape::Turn { .. })
        && leaf.pose.x.x.abs() > 1.0 - 1e-9
        && leaf.pose.at.y.hypot(leaf.pose.at.z) < 1e-6
}

fn apart(places: Vec<f64>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for x in places {
        if out.len() < 4 && out.iter().all(|known| (known - x).abs() > 1e-3) {
            out.push(x);
        }
    }
    out.sort_by(f64::total_cmp);
    out
}

fn slots(body: &Body) -> Vec<f64> {
    let solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    if !solid.into_iter().all(coaxial) {
        return Vec::new();
    }
    let cut = body.leaves.iter().filter(|leaf| leaf.cut);
    let flat = cut.filter(|leaf| matches!(leaf.shape, Shape::Extrude { .. }));
    apart(flat.map(|leaf| leaf.bounds.middle().x).collect())
}
