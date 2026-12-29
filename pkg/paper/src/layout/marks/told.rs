use crate::lower::{Quantity, Value};

use crate::layout::check::{Told, number};
use crate::layout::marks::feature::Seen;
use crate::layout::marks::pick::Fact;
use crate::layout::marks::spread::{Scene, Sketch};

pub(crate) fn told(scene: &Scene<'_>, sketch: &Sketch) -> Vec<Told> {
    let seen = Seen {
        root: scene.root,
        frame: scene.frame,
        form: &sketch.form,
        home: "",
    };
    let length = |value: f64| Value::Number(Quantity::length(value));
    let mut out = Vec::new();
    for fact in &sketch.choice.facts {
        let (kind, name, facts) = match fact {
            Fact::Circle { at, r, hole, sized } => (
                "circle",
                seen.called(*at, Some(*r)),
                vec![
                    ("d", length(2.0 * r)),
                    ("hole", Value::Flag(*hole)),
                    ("sized", Value::Flag(*sized)),
                ],
            ),
            Fact::Slope { at, angle, sized } => (
                "slope",
                seen.called(*at, None),
                vec![("angle", number(*angle)), ("sized", Value::Flag(*sized))],
            ),
            Fact::Size {
                angular,
                sign,
                value,
                twice,
            } => {
                let name = format!("{sign}{value:.2}");
                if *twice {
                    let say = format!(
                        "{name} repeats what the other sizes give; drop it or write `say = \"(<>)\"`"
                    );
                    out.push(Told::fault(&name, say));
                }
                let measured = if *angular {
                    Value::Number(Quantity::turn(value.to_radians()))
                } else {
                    length(*value)
                };
                let facts = vec![("value", measured), ("twice", Value::Flag(*twice))];
                ("size", name, facts)
            }
            Fact::Input { name, sized } => {
                ("input", name.clone(), vec![("sized", Value::Flag(*sized))])
            }
            Fact::Shape { loose } => {
                let mut names: Vec<String> =
                    loose.iter().map(|(at, r)| seen.called(*at, *r)).collect();
                names.dedup();
                if !names.is_empty() {
                    let more = names.len().saturating_sub(4);
                    let first = names.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
                    let rest = if more > 0 {
                        format!(" and {more} more")
                    } else {
                        String::new()
                    };
                    let say =
                        format!("the sizes do not fix {first}{rest}; add a size or drop a `hide`");
                    out.push(Told::fault(&scene.root.path, say));
                }
                let count = loose.iter().fold(0.0, |count, _| count + 1.0);
                (
                    "shape",
                    scene.root.path.clone(),
                    vec![("loose", number(count))],
                )
            }
        };
        out.push(Told { kind, name, facts });
    }
    out
}
