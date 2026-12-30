use std::path::Path;

use crate::fs::error::FsError;

pub trait Fs {
    fn read(&self, path: &str) -> Result<Vec<u8>, FsError>;

    fn exists(&self, path: &str) -> Result<bool, FsError>;

    fn write_atomic(&mut self, path: &str, data: &[u8]) -> Result<(), FsError>;

    fn list(&self, dir: &str) -> Result<Vec<String>, FsError>;

    fn is_dir(&self, path: &str) -> Result<bool, FsError>;

    fn remove(&mut self, path: &str) -> Result<(), FsError>;

    fn root(&self) -> Option<&Path> {
        None
    }
}
