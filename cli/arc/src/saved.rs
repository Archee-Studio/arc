use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use arc_sys::fs::Fs;

use crate::error::DriveError;
use crate::files::read_utf8;

pub(crate) enum Saved<'a> {
    File(&'a dyn Fs),
    Git(Commit),
}

pub(crate) struct Commit {
    here: PathBuf,
    top: PathBuf,
    hash: String,
    files: BTreeSet<String>,
    read: RefCell<BTreeMap<String, Option<String>>>,
}

fn git(folder: &Path, words: &[&str]) -> Option<String> {
    let done = Command::new("git").arg("-C").arg(folder).args(words).output().ok()?;
    done.status.success().then(|| String::from_utf8(done.stdout).ok()).flatten()
}

fn flat(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

impl Commit {
    fn find(root: &Path, rev: &str, file: &str) -> Option<Self> {
        let here = root.canonicalize().ok()?;
        let folder = here.join(file).parent()?.canonicalize().ok()?;
        let top = PathBuf::from(git(&folder, &["rev-parse", "--show-toplevel"])?.trim()).canonicalize().ok()?;
        let hash = git(&top, &["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("{rev}^{{commit}}")])?;
        let hash = hash.trim().to_owned();
        let files = git(&top, &["ls-tree", "-r", "-z", "--name-only", &hash])?;
        let files = files.split('\0').filter(|file| !file.is_empty()).map(str::to_owned).collect();
        Some(Self { here, top, hash, files, read: RefCell::default() })
    }

    fn read(&self, path: &str) -> Option<String> {
        let full = flat(&self.here.join(path));
        let name = full.strip_prefix(&self.top).ok()?.to_str()?.replace('\\', "/");
        if !self.files.contains(&name) {
            return None;
        }
        let known = self.read.borrow().get(&name).cloned();
        known.unwrap_or_else(|| {
            let text = git(&self.top, &["show", &format!("{}:{name}", self.hash)]);
            self.read.borrow_mut().insert(name, text.clone());
            text
        })
    }
}

impl<'a> Saved<'a> {
    pub(crate) fn find(fs: &'a dyn Fs, since: &str, file: &str) -> Result<(Self, String), DriveError> {
        if since.ends_with(".arcl") {
            return Ok((Self::File(fs), since.to_owned()));
        }
        let commit = fs.root().and_then(|root| Commit::find(root, since, file)).ok_or_else(|| {
            DriveError::Usage(format!(
                "`{since}` is no version of `{file}` that git knows; give a commit, branch or tag (`--since HEAD`), or an older .arcl file"
            ))
        })?;
        let saved = Self::Git(commit);
        if saved.read(file).is_none() {
            return Err(DriveError::Usage(format!(
                "`{file}` is not in `{since}`; give a later version, one that `git log -- {file}` lists"
            )));
        }
        Ok((saved, file.to_owned()))
    }

    pub(crate) fn read(&self, path: &str) -> Option<String> {
        match self {
            Self::File(fs) => read_utf8(*fs, path).ok(),
            Self::Git(commit) => commit.read(path),
        }
    }
}
