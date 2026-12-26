use std::cell::Cell;
use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use serde::de::DeserializeOwned;

const DEPTH: usize = 2048;

thread_local! {
    static WHOLE: Cell<bool> = const { Cell::new(false) };
}

static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("the store could not be written: {0}")]
    Write(#[from] ciborium::ser::Error<std::io::Error>),
    #[error("the store could not be read: {0}")]
    Read(#[from] ciborium::de::Error<std::io::Error>),
}

struct Whole(bool);

impl Whole {
    fn on() -> Self {
        Self(WHOLE.with(|whole| whole.replace(true)))
    }
}

impl Drop for Whole {
    fn drop(&mut self) {
        WHOLE.with(|whole| whole.set(self.0));
    }
}

#[must_use]
pub fn whole() -> bool {
    WHOLE.with(Cell::get)
}

#[must_use]
pub fn plain<T: ?Sized>(_: &T) -> bool {
    !whole()
}

pub fn write<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, StoreError> {
    let _whole = Whole::on();
    let mut out = Vec::new();
    ciborium::into_writer(value, &mut out)?;
    Ok(out)
}

pub fn read<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, StoreError> {
    Ok(ciborium::de::from_reader_with_recursion_limit(
        bytes, DEPTH,
    )?)
}

#[must_use]
pub fn intern(text: String) -> &'static str {
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = names.get(text.as_str()) {
        return found;
    }
    let kept: &'static str = Box::leak(text.into_boxed_str());
    names.insert(kept);
    kept
}

#[cfg(test)]
#[path = "store.test.rs"]
mod tests;
