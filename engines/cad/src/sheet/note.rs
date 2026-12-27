#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note(pub String);

pub(crate) const SIZE_LEFT_OUT: &str = ".cad.dims` is left out";

pub const ERROR: &str = "error: ";

impl Note {
    #[must_use]
    pub fn lost_a_size(&self) -> bool {
        self.0.contains(SIZE_LEFT_OUT)
    }
}
