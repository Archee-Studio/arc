use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carries {
    Sheet,
    Solid,
    Mesh,
    Table,
    Machine,
}

impl Carries {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sheet => "sheet",
            Self::Solid => "solid",
            Self::Mesh => "mesh",
            Self::Table => "table",
            Self::Machine => "machine",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub bytes: Vec<u8>,
}

impl File {
    #[must_use]
    pub fn new(path: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            path: path.into(),
            bytes: bytes.into(),
        }
    }

    #[must_use]
    pub fn ending(&self) -> &str {
        ending(&self.path)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Made {
    pub files: Vec<File>,
    pub notes: Vec<String>,
    pub focused: bool,
}

impl From<File> for Made {
    fn from(file: File) -> Self {
        Self {
            files: vec![file],
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub count: usize,
    pub skipped: usize,
    pub summary: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wish {
    pub focus: Option<String>,
    pub width_px: u32,
    pub engine: Option<String>,
}

#[derive(Default)]
pub struct Shelf {
    held: RefCell<BTreeMap<TypeId, Rc<dyn Any>>>,
    missing: Option<String>,
}

impl fmt::Debug for Shelf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Shelf").field("missing", &self.missing).finish_non_exhaustive()
    }
}

impl Shelf {
    pub fn put<T: Any>(&self, thing: T) -> Rc<T> {
        let thing = Rc::new(thing);
        let _old = self.held.borrow_mut().insert(TypeId::of::<T>(), Rc::<T>::clone(&thing));
        thing
    }

    pub fn miss(&mut self, why: String) {
        self.missing = Some(why);
    }

    #[must_use]
    pub fn find<T: Any>(&self) -> Option<Rc<T>> {
        let held = self.held.borrow().get(&TypeId::of::<T>()).cloned()?;
        held.downcast::<T>().ok()
    }

    pub fn need<T: Any>(&self) -> Result<Rc<T>, String> {
        self.find().ok_or_else(|| {
            let usual = || format!("no {} was given", std::any::type_name::<T>());
            self.missing.clone().unwrap_or_else(usual)
        })
    }

    pub fn make<T: Any>(&self, how: impl FnOnce() -> Result<T, String>) -> Result<Rc<T>, String> {
        match self.find() {
            Some(known) => Ok(known),
            None => Ok(self.put(how()?)),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Work<'a> {
    pub name: &'a str,
    pub setting: Option<&'a str>,
    pub wish: &'a Wish,
    pub shelf: &'a Shelf,
}

pub type Write = fn(&Work<'_>) -> Result<Made, String>;
pub type Read = fn(&[u8]) -> Result<Found, String>;

#[derive(Clone, Copy, Debug)]
pub struct Format {
    pub name: &'static str,
    pub endings: &'static [&'static str],
    pub settings: &'static [&'static str],
    pub carries: Carries,
    pub without: &'static str,
    pub known: fn(&[u8]) -> bool,
    pub write: Option<Write>,
    pub read: Option<Read>,
}

impl Format {
    #[must_use]
    pub fn ends(&self, ending: &str) -> bool {
        self.name == ending || self.endings.contains(&ending)
    }
}

#[must_use]
pub fn ending(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or("", |(_, ending)| ending)
}

#[must_use]
pub fn unmarked(_: &[u8]) -> bool {
    false
}

#[must_use]
pub fn pick<'r>(rows: &'r [Format], asked: &str) -> Option<(&'r Format, Option<&'static str>)> {
    let asked = asked.trim_start_matches('.').to_ascii_lowercase();
    let named = |text: &str| {
        rows.iter()
            .find(|row| row.name == text)
            .or_else(|| rows.iter().find(|row| row.ends(text)))
    };
    if let Some(row) = named(&asked) {
        return Some((row, None));
    }
    let (name, setting) = asked.split_once('-')?;
    let row = named(name)?;
    let setting = row.settings.iter().find(|known| **known == setting)?;
    Some((row, Some(*setting)))
}

#[must_use]
pub fn detect<'r>(rows: &'r [Format], path: &str, bytes: &[u8]) -> Option<&'r Format> {
    let ending = ending(path).to_ascii_lowercase();
    rows.iter()
        .find(|row| (row.known)(bytes))
        .or_else(|| rows.iter().find(|row| row.read.is_some() && row.ends(&ending)))
}

#[must_use]
pub fn names(rows: &[Format]) -> Vec<String> {
    rows.iter()
        .flat_map(|row| {
            let set = row.settings.iter().map(|setting| format!("{}-{setting}", row.name));
            std::iter::once(row.name.to_owned()).chain(set)
        })
        .collect()
}
