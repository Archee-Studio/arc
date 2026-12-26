use std::collections::{BTreeMap, BTreeSet};

use arc_geom::sheet::ops::{Act, Dropped, Item, LayerVerb, Replacement, SheetOp};
use arc_geom::sheet::{CannotSave, Change, Draft, Drawing, Edit, Key, Name};

const FARTHEST: f64 = 1e9;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mark {
    pub(crate) layer: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum State {
    Mark(Mark),
    Layer { name: String, locked: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sheet {
    pub(crate) marks: BTreeMap<u64, Mark>,
    pub(crate) layers: BTreeMap<Name, (String, bool)>,
    next: u64,
}

#[derive(Default)]
struct Pen {
    names: BTreeMap<String, String>,
    reads: BTreeSet<Key>,
}

impl Sheet {
    pub(crate) fn new(marks: u32, layers: &[&str]) -> Self {
        let first = layers.first().copied().unwrap_or("0");
        Self {
            marks: (0..marks)
                .map(|at| {
                    let mark = Mark {
                        layer: first.to_owned(),
                        x: f64::from(at) * 10.0,
                        y: 0.0,
                    };
                    (u64::from(at) + 1, mark)
                })
                .collect(),
            layers: layers
                .iter()
                .map(|name| (Name::new(name), ((*name).to_owned(), false)))
                .collect(),
            next: u64::from(marks) + 1,
        }
    }

    pub(crate) fn same(&self, other: &Self) -> bool {
        self.marks == other.marks && self.layers == other.layers
    }

    fn open(&self, layer: &str, pen: &mut Pen) -> Result<(), String> {
        pen.reads.insert(Key::layer(layer));
        match self.layers.get(&Name::new(layer)) {
            None => Err(format!("layer {layer} does not exist")),
            Some((_, true)) => Err(format!("layer {layer} is locked")),
            Some(_) => Ok(()),
        }
    }

    fn find(&self, name: &str, pen: &mut Pen) -> Result<u64, String> {
        let real = pen.names.get(name).map_or(name, String::as_str);
        let handle = u64::from_str_radix(real, 16).map_err(|err| format!("{name}: {err}"))?;
        pen.reads.insert(Key::Entity(handle));
        let mark = self
            .marks
            .get(&handle)
            .ok_or_else(|| format!("handle {name} is not on the sheet"))?;
        let layer = mark.layer.clone();
        self.open(&layer, pen)?;
        Ok(handle)
    }

    fn add(&mut self, mark: Mark, name: Option<&String>, pen: &mut Pen) {
        let handle = self.next;
        self.next += 1;
        self.marks.insert(handle, mark);
        if let Some(name) = name {
            pen.names.insert(name.clone(), format!("{handle:X}"));
        }
    }

    fn run(&mut self, op: &SheetOp, pen: &mut Pen) -> Result<(), String> {
        let targets = op
            .handles
            .iter()
            .map(|name| self.find(name, pen))
            .collect::<Result<Vec<_>, _>>()?;
        match &op.act {
            Act::Move(by) => {
                for handle in &targets {
                    let mark = self.marks.get_mut(handle).unwrap();
                    mark.x += by.dx;
                    mark.y += by.dy;
                }
            }
            Act::Copy(copy) => {
                for (at, handle) in targets.iter().enumerate() {
                    let mut mark = self.marks[handle].clone();
                    mark.x += copy.dx;
                    mark.y += copy.dy;
                    self.add(mark, copy.new_handles.get(at), pen);
                }
            }
            Act::Delete(_) => {
                for handle in &targets {
                    self.marks.remove(handle);
                }
            }
            Act::SetProps(props) => {
                if let Some(layer) = &props.layer {
                    self.open(layer, pen)?;
                    for handle in &targets {
                        self.marks.get_mut(handle).unwrap().layer.clone_from(layer);
                    }
                }
            }
            Act::Create(create) => {
                for (item, name) in create.items.iter().zip(&create.new_handles) {
                    let Item::Line { look, p } = item else {
                        return Err("the model draws lines".to_owned());
                    };
                    self.open(&look.layer, pen)?;
                    let mark = Mark {
                        layer: look.layer.clone(),
                        x: p[0],
                        y: p[1],
                    };
                    self.add(mark, Some(name), pen);
                }
            }
            Act::Replace(Replacement::Extend { bounds, .. }) => {
                let bound = self.find(&bounds[0], pen)?;
                let x = self.marks[&bound].x;
                for handle in &targets {
                    self.marks.get_mut(handle).unwrap().x = x;
                }
            }
            Act::Layer(action) => {
                let key = Name::new(&action.name);
                pen.reads.insert(Key::Layer(key.clone()));
                if action.action == LayerVerb::New {
                    self.layers
                        .entry(key)
                        .or_insert_with(|| (action.name.clone(), false));
                    return Ok(());
                }
                let Some((name, locked)) = self.layers.get(&key).cloned() else {
                    return Err(format!("layer {} does not exist", action.name));
                };
                match action.action {
                    LayerVerb::Lock | LayerVerb::Unlock => {
                        let locked = action.action == LayerVerb::Lock;
                        self.layers.insert(key, (name, locked));
                    }
                    LayerVerb::Rename => {
                        let new = action.new_name.clone().unwrap();
                        let fresh = Name::new(&new);
                        pen.reads.insert(Key::Layer(fresh.clone()));
                        if self.layers.contains_key(&fresh) {
                            return Err(format!("layer {new} exists already"));
                        }
                        self.layers.remove(&key);
                        for mark in self.marks.values_mut() {
                            if Name::new(&mark.layer) == key {
                                mark.layer.clone_from(&new);
                            }
                        }
                        self.layers.insert(fresh, (new, locked));
                    }
                    _ => return Err("the model does not do that to a layer".to_owned()),
                }
            }
            other => return Err(format!("the model has no {}", other.kind())),
        }
        Ok(())
    }

    fn keys(&self) -> BTreeSet<Key> {
        let marks = self.marks.keys().copied().map(Key::Entity);
        marks
            .chain(self.layers.keys().cloned().map(Key::Layer))
            .collect()
    }
}

impl Drawing for Sheet {
    type State = State;

    fn draft(&self, edit: &Edit) -> Draft<State> {
        let mut sheet = self.clone();
        let mut pen = Pen::default();
        let mut dropped = Vec::new();
        for op in &edit.ops {
            let (was, names) = (sheet.clone(), pen.names.clone());
            if let Err(reason) = sheet.run(op, &mut pen) {
                (sheet, pen.names) = (was, names);
                dropped.push(Dropped {
                    op: op.id.clone(),
                    reason,
                    target: op.handles.first().cloned().unwrap_or_default(),
                });
            }
        }
        let after = self
            .keys()
            .union(&sheet.keys())
            .filter(|key| self.state(key) != sheet.state(key))
            .map(|key| (key.clone(), sheet.state(key)))
            .collect();
        Draft {
            after,
            reads: pen.reads,
            dropped,
            handle_map: pen.names,
            next_handle: Some(sheet.next),
        }
    }

    fn state(&self, key: &Key) -> Option<State> {
        match key {
            Key::Entity(handle) => self.marks.get(handle).cloned().map(State::Mark),
            Key::Layer(name) => self
                .layers
                .get(name)
                .cloned()
                .map(|(name, locked)| State::Layer { name, locked }),
            Key::Linetype(_) | Key::Block(_) | Key::Object(_) | Key::CurrentLayer => None,
        }
    }

    fn apply(&mut self, changes: &[Change<State>], next_handle: Option<u64>) {
        self.next = self.next.max(next_handle.unwrap_or(0));
        for change in changes {
            match (&change.key, change.after.clone()) {
                (Key::Entity(handle), Some(State::Mark(mark))) => {
                    self.next = self.next.max(handle + 1);
                    self.marks.insert(*handle, mark);
                }
                (Key::Entity(handle), None) => {
                    self.marks.remove(handle);
                }
                (Key::Layer(own), Some(State::Layer { name, locked })) => {
                    self.layers.insert(own.clone(), (name, locked));
                }
                (Key::Layer(own), None) => {
                    self.layers.remove(own);
                }
                (key, state) => panic!("{key:?} cannot hold {state:?}"),
            }
        }
    }

    fn keeps(&self, changes: &[Change<State>], _: Option<u64>) -> Result<(), CannotSave> {
        let far = changes
            .iter()
            .any(|own| matches!(&own.after, Some(State::Mark(mark)) if mark.x > FARTHEST));
        if far {
            return Err(CannotSave(
                "the file cannot hold a mark so far out".to_owned(),
            ));
        }
        Ok(())
    }
}
